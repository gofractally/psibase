# Tokens

The token service of a psibase network: what it is, what every word of its interface means,
how to build with it, and a complete reference.

This document describes the service installed on the account `tokens`, its query service
`tokens+1`, and the wallet's client plugin, as they are in the source beside it. Every claim
about behaviour rests on the code or on a test, and each reference entry ends with a
`Source:` line so that it can be checked. Paths in `Source:` lines are relative to
`packages/user/Tokens/` unless they begin with `rust/` or `packages/`.

Where the code and the notes did not settle a meaning, this document says "not established"
and lists the point in [Open questions](#7-open-questions). It does not guess.

## Contents

- [1. What Tokens is](#1-what-tokens-is)
- [2. Concepts](#2-concepts)
  - [2.1 Token](#21-token)
  - [2.2 Issuer](#22-issuer)
  - [2.3 Precision, and how an amount is written and
    stored](#23-precision-and-how-an-amount-is-written-and-stored)
  - [2.4 Address](#24-address)
  - [2.5 Address type (`kind`)](#25-address-type-kind)
  - [2.6 Pockets: several separate amounts for
    yourself](#26-pockets-several-separate-amounts-for-yourself)
  - [2.7 The tag: its data type and who writes it](#27-the-tag-its-data-type-and-who-writes-it)
  - [2.8 What a row costs, in bytes](#28-what-a-row-costs-in-bytes)
  - [2.9 Balance](#29-balance)
  - [2.10 Transfer](#210-transfer)
  - [2.11 Accepting a token, the arrival setting, and
    waiting](#211-accepting-a-token-the-arrival-setting-and-waiting)
  - [2.12 Escrow](#212-escrow)
  - [2.13 Terms](#213-terms)
  - [2.14 Orders](#214-orders)
  - [2.15 Memo, `data`, and the `flags` of a transfer](#215-memo-data-and-the-flags-of-a-transfer)
  - [2.16 Token settings (the token's `flags`)](#216-token-settings-the-tokens-flags)
  - [2.17 Mint and burn as conventions](#217-mint-and-burn-as-conventions)
  - [2.18 Receipts: the merkle event and the three bits that ask for
    it](#218-receipts-the-merkle-event-and-the-three-bits-that-ask-for-it)
  - [2.19 Issuer overrides (proxied tokens)](#219-issuer-overrides-proxied-tokens)
  - [2.20 Cancelling an issuance](#220-cancelling-an-issuance)
  - [2.21 Three different things called "standing"](#221-three-different-things-called-standing)
  - [2.22 Sub-accounts](#222-sub-accounts)
  - [2.23 Events, in one paragraph](#223-events-in-one-paragraph)
  - [2.24 Token statistics](#224-token-statistics)
- [3. Tutorial](#3-tutorial)
  - [3.1 Create a token](#31-create-a-token)
  - [3.2 Issue](#32-issue)
  - [3.3 Send, accept, and refuse](#33-send-accept-and-refuse)
  - [3.4 A transfer that waits and settles](#34-a-transfer-that-waits-and-settles)
  - [3.5 An escrow between buyer, seller and agent](#35-an-escrow-between-buyer-seller-and-agent)
  - [3.6 Reading balances and history by query, with
    paging](#36-reading-balances-and-history-by-query-with-paging)
  - [3.7 Calling from another service](#37-calling-from-another-service)
  - [3.8 Calling the client plugin, and a UI that stays current from its
    events](#38-calling-the-client-plugin-and-a-ui-that-stays-current-from-its-events)
- [4. Reference: public](#4-reference-public)
  - [4.1 Actions](#41-actions)
  - [4.2 UI events of the service (signals)](#42-ui-events-of-the-service-signals)
  - [4.3 Queries (the query service's schema)](#43-queries-the-query-services-schema)
  - [4.4 Client plugin](#44-client-plugin)
  - [4.5 Other modules the package ships](#45-other-modules-the-package-ships)
  - [4.6 Types of the service](#46-types-of-the-service)
  - [4.7 Types of the client plugin](#47-types-of-the-client-plugin)
- [5. Reference: internal](#5-reference-internal)
  - [5.1 Data model: tables, keys, indices](#51-data-model-tables-keys-indices)
  - [5.2 Indexers](#52-indexers)
  - [5.3 Dependencies](#53-dependencies)
- [6. Errors](#6-errors)
- [7. Open questions](#7-open-questions)
  - [7.1 The service](#71-the-service)
  - [7.2 The query service](#72-the-query-service)
  - [7.3 The client plugin](#73-the-client-plugin)
  - [7.4 The client plugin's types](#74-the-client-plugins-types)
  - [7.5 Planned changes](#75-planned-changes)

## 1. What Tokens is

Tokens is a ledger. It records how much of each token exists and where every unit of it is.
Anyone can create a token; the account that creates it is its **issuer**, for good.

The whole model is one sentence: **every amount of a token is at exactly one address, and
every movement of funds is one transfer from one address to another.** An address is a pair
of accounts, the **trustee** who keeps the funds and the **beneficiary** they are kept for,
with a type and an optional tag. When the two accounts are the same account, the address is
that account's own balance. When they differ, the address is an **escrow**: one account
keeping funds for another, on terms fixed when the escrow opens.

Everything else is that one transfer with a convention on the addresses:

```
                     transfer(token, from, to, amount, memo, data, flags, terms)

  {issuer, issuer, unissued}  --mint-->   {issuer, issuer}        the issuer's balance
  {alice, alice}              --pay--->   {bob, bob}              lands, if bob lets it
  {alice, alice}              --pay--->   {alice, bob, waiting}   waits, if bob must agree
  {alice, bob, waiting}       --accept->  {bob, bob}              bob takes it
  {alice, bob, waiting}       --refuse->  {alice, alice}          bob sends it back
  {alice, alice}              --deposit-> {exchange, alice, 16}   an app keeps it for alice
  {exchange, alice, 16}       --withdraw> {alice, alice}          alice takes it back
  {alice, alice}              --burn--->  {issuer, issuer, retired}   destroyed
```

There is no separate "deposit", "withdraw", "claim", "refund" or "recall" action. A wallet, an
exchange, an escrow agent and a billing service all use the same eight arguments. What differs
is who may take funds out of an address and what happens when funds arrive at one, and both
are decided by a small set of bits stored with each address (its **terms** and its
**orders**) and with each token (its **settings**).

Three things about the service surprise people who know other token systems:

1. **Nobody can put a token into your balance before you accept the token.** Accepting a
   token (`accept`) is agreeing to its issuer's terms. Until then, what is sent to you waits
   in an escrow that the sender keeps for you.
2. **The issuer has rights over every address of its token** (to take funds, to freeze an
   address, to cancel the whole issuance) unless it gave them up. The rights a token's issuer
   still has are public, in the token's record, and a wallet shows them before you accept.
3. **Memo and data are kept only in the transfer's log entry, for 18 months.** No address
   row holds them. Every transfer has a number, and its entry in the service's history log
   is read by that number, by the transfer's parties only.

## 2. Concepts

Each idea is defined here before it is used later. The examples use three people (`alice`,
`bob`, `carol`), an app account (`exchange`) and token number 7 with precision 4.

### 2.1 Token

A token is a kind of money kept by this service: one numbered record and the amounts that
belong to it.

- A token is identified by its **number** (`token_id`, a 32-bit number). Tokens are numbered
  from 1 in the order they are created. A number is never used twice, not even after the
  token is cancelled and removed.
- A token may also have a **name** given by its issuer (`setName`, or `createNamed` when the
  token is created). A token is then called `issuer.name`, for example `mybank.usd-savings`.
  A name is given once and never changed, and it is unique for its issuer. See "A token's
  name" below.
- A token may have an **icon**: the content id of an image file in the content store (the
  Files app, `ipfs`), set and removed by the issuer (`setIcon`, `removeIcon`). See "A
  token's icon" below.
- A token may have **display data**: what its issuer says it is (`describe`: a display name,
  a description, the words on its coin's rim) and the two tokens it stands for
  (`setHalves`). None of it is the token's identity. See "A token's display data" below.

There is no symbol and no symbol service: nothing but the issuer names a token, and nothing
is bought to name one. A person who wants a word of their own for a token keeps it on their
side, as with a contact. No unit is stored either: what a token tracks or is worth is the
issuer's statement in its own terms and documentation.

**A token's name.** The name is ONE 64-bit number: the code of a text of at most 18
characters `a`-`z`, `0`-`9` and `-`, a letter first, with no two hyphens together. The coder
is `psio::compress_name::name_to_number`, the coder of identifier names. It is not the coder
of an account's name: an account's name has at most 10 characters and its own coder, so the
same text is two different numbers as a token's name and as an account's. Where a token's
name is compared with an account's, the texts are compared. Not every text of 12 to 18
characters has a code that fits 64 bits; such a text is not a name. An issuer groups its
tokens with a hyphen inside the name: `bridge-a.btc-main`, `mybank.usd-savings`. There are no
capital letters in a name, and nothing is upper-cased anywhere a token is shown.

The type is `TokenName` (`psibase::services::token_types::TokenName { value: u64 }`): 8 bytes
little-endian in PSSZ, 8 bytes big-endian in a key, its text in JSON and GraphQL.
`TokenName::from_exact(text)` gives a text's code or nothing; `.text()` gives the text back,
or nothing for a number that is no name's code.

**What the service checks.** `setName` and `createNamed` take the number and refuse 0 and
every number that is not the exact code of a text ("not a token name"): the number is
decoded with the coder and must encode back to itself. So no stored name is without its
text, and no two stored numbers read as one text. Whoever sends a name makes it from text
with `TokenName::from_exact` (the wallet's plugin does, and refuses in plain words what is
no name), and whoever shows a name shows `TokenName::text`. (The coder's tables are about
3 KB of the action service's data; the service's data is not limited.)

**How a token is called: one rule.** Everywhere a token is shown, typed or parsed:

| The token | Is called | Example |
|---|---|---|
| Its name's text equals its issuer's account name | the name alone | `psi` (the token `psi` of the account `psi`) |
| Named otherwise | `issuer.name` | `mybank.usd-savings`, `alice.psi` |
| Not named | `issuer.#number` | `alice.#7` |

So a short name is held by owning the account of that name. The rule is one function in each
place that needs it: `psibase::services::token_types::label(issuer, name, id)` for any
service or page outside this package (a service that shows a token calls
`psibase::services::tokens::label_of(token_id, issuer)`, which is one `getName`), and
`tokens_core::name::label` inside it; a chain test holds the two together. The query service
answers it as `Token.label`, the client plugin as `TokenInfo.label`.

**What a person types for a token** is the same rule read backwards
(`tokens_core::name::typed`): a number (`7`, `#7`); a number with its issuer (`alice.#7`);
`issuer.name` (`mybank.usd-savings`); or one word (`psi`), which is the token of that name
issued by the account of that name. A number written with an issuer names the token of that
number only where that account is its issuer: `typed` gives the issuer with the number, the
reader checks it against the token's record, and a number written with another account is
refused: "bob.#7 is not a token: token 7 is alice.gold." The longest label a token can have, and so
the longest text that names one, is 47 characters (`tokens_core::name::MAX_LABEL`): an
account's spelling (24), a sub-account's suffix (`+255`, 4), the dot, and a name (18). The
issuer in a label a person is shown is the account's SPELLING: for an account whose name is
hashed (the text of its number is `#` and 13 characters) the wallet's client plugin asks its
host for the spelling and words the label itself, and the issuer a person types is the account
stored under exactly that spelling. Accounts are compared by number, never by either text. The
query service's `label` field is made of the text of the issuer's number. Whatever
bounds a typed token's length bounds it by this, and refuses longer text: it is never cut. The wallet's plugin lower-cases what a person types before it reads it.

**The network's token.** The account `psi` issues the network's token and names it `psi`, so
it is called `psi`. It is created at boot by the `genesis` service acting as `psi`
(`genesis::ISSUER`, `genesis::TOKEN_NAME`); all of it is issued to `genesis`, which holds and
releases it. `psi` is a plain account with no code. Nothing in Tokens knows this token: it is
a token like any other, and a service that takes payment names the token it takes in its own
settings.

**A token's icon.** The icon is the 36 bytes of a content id (`psibase::PackageHandle`: the
version, the codec, the hash's code and length, the 32 bytes of the hash), kept in a row of
its own (`IconTable`). The service checks that the bytes are a content id's ("not a
content id") and asks the content store for the file's size: a handle the store has no file
under, or a file over 32 KiB, is refused. A page asks for the image
through its own host, at `/proxy/ipfs/ipfs/<content id as text>` (the text is 59 characters,
`b` and then base32 in lower case); anything outside a page (a script, the command line)
reads it from the Files app's host, `https://ipfs.<network>/ipfs/<content id as text>`. If
the file is not in the store, or is removed from it, the page shows no icon. The query service answers the icon as `Token.icon` (the scalar `ContentId`), the
client plugin as `TokenInfo.icon` (the 36 bytes).

**A token's display data.** What a wallet shows of a token beside its unique name is data
registered with this service, so that no code of an issuer's or a keeper's is asked for it.
There are four kinds, each in a table of its own that **no transfer and no action but its
own reads or writes**:

| What | Said by | With | Kept in |
|---|---|---|---|
| A token's words: a display name (at most 32 bytes), a description (at most 60 characters), the words on its coin's rim (at most 16 bytes) | The token's issuer | `describe` | `WordsTable` |
| An account's mark: an image in the content store, shown as the back of the coins of the tokens the account issues | Any account, for itself | `setMark`, `removeMark` | `MarkTable` |
| A trustee's name for a kind of account it keeps ("Trading balance" for kind 16; at most 24 bytes) | The trustee | `nameKind` | `KindNameTable` |
| The two tokens a token stands for (a pool's share) | The token's issuer | `setHalves` | `HalvesTable` |

Each text is one line of UTF-8 (a control character, or a line or paragraph separator, is
refused) and is held to its bound;
the service judges nothing else of it. **The texts are shown as text beside the token's
unique name (`issuer.name`), never in its place and never as an account**: two tokens may
say the same words, so nothing here identifies a token. A mark is held to an icon's rule (a
content id, a file the store has, at most 32 KiB); what kind of image the file is, is not
known to the service, and whoever draws it checks it. The halves are the issuer's word: the
service does not know what a share is redeemed for. A token's words and halves are removed
with its record when a cancelled token is swept; a mark and a kind's name are an account's
and stay. Read by the queries `tokensDisplay`, `marks` and `kindNames`.

Stored in: `TokenTable` (the record), `TotalsTable` (issued and retired), `NameTable`,
`IconTable`, `WordsTable`, `HalvesTable`. Changed by: `create`, `createWith`,
`createNamed`, `setTokenConf`, `setProxies`, `giveUpProxy`, `setName`, `setIcon`,
`removeIcon`, `describe`, `setHalves`, `cancel`, `sweep`. Read by: `getToken`, `getName`, `getNamed`.

Source: `rust/psibase/src/services/token_types/name.rs:33` (`TokenName`), `:91` (`label`),
`rust/psibase/src/services/tokens.rs:248` (`label_of`), `core/src/name.rs:1`, `:72`
(`label`), `:95` (`typed`), `core/src/lib.rs:42` (`Handle`), `:55` (`is_content_id`),
`rust/psibase/src/services/token_types/content_id.rs:31`,
`packages/user/Genesis/service/src/lib.rs:35` (`ISSUER`), `:122` (`create_token`)

### 2.2 Issuer

The issuer of a token is the account that created it. No action changes a token's issuer.
Who controls that account is the business of the account's own authorization service, not
of Tokens.

The issuer:

- **mints**: it alone moves funds out of the token's unissued address;
- has, on **every address of its token**, the right to take funds, to put funds in, and to
  freeze, unless the token's settings say it gave the right up (see
  [Token settings](#216-token-settings-the-tokens-flags));
- may **cancel** the issuance, unless it gave that up;
- may **name** the token and set its **icon**;
- reads only the addresses it is a party of, unless the token was created with the setting
  "the issuer sees all";
- may, if the token was created with the right, have groups of the token's actions ask its
  own service first (see [Issuer overrides](#219-issuer-overrides-proxied-tokens)).

The issuer's own balance `{issuer, issuer}` is its **treasury**: an own balance like any
other.

### 2.3 Precision, and how an amount is written and stored

A token's **precision** is the number of decimal places an amount of it is shown with, from 0
to 8. It is fixed when the token is created.

**The service stores and takes every amount as a whole number of the token's smallest
unit**, a 64-bit unsigned number. Precision changes only how the number is shown:

| Precision | Stored amount | Shown as |
|---|---|---|
| 4 | 12345 | `1.2345` |
| 4 | 5 | `0.0005` |
| 2 | 0 | `0.00` |
| 0 | 7 | `7` |

So in every action (`transfer`, `mint`, `create`'s `max_issued`, ...) and in every stored
event, an amount is the whole number. To send "1.5" of a precision-4 token you pass 15000.
The type is `Quantity` (one 64-bit number). The query service and the client plugin show
amounts as decimal text; each says so in its own reference.

Text form (as the wallet reads what a person types): digits with at most one point and at
most `precision` digits after it; no sign, no exponent, no grouping.

Source: `core/src/decimal.rs:8`, `core/src/decimal.rs:22`, `core/src/lib.rs:42`,
`rust/psibase/src/services/token_types/quantity.rs:35`

### 2.4 Address

An **address** says where funds of a token are. It has four parts:

| Part | Meaning |
|---|---|
| `trustee` | The account that keeps the funds |
| `beneficiary` | The account the funds are kept for |
| `kind` | The address type, one byte (next section) |
| `tag` | One 64-bit number that tells several addresses of the same accounts and kind apart; 0 for none |

Written `{trustee, beneficiary, kind, tag}` in this document, and
`trustee.beneficiary[.kind[.tag]]` in the source's comments.

**The type is fixed and final.** `Address { trustee: AccountNumber, beneficiary:
AccountNumber, kind: Kind, tag: Tag }` packs to 25 bytes in PSSZ, with nothing before or
between its members: the trustee's number (8 bytes), the beneficiary's (8), the kind (1),
the tag (8), each little-endian. No member is ever added (`definition_will_not_change`):
other services keep an address in their own rows and events. The service's type and the one
every caller has (`psibase::services::tokens::Address`) are held to the same bytes by a
test. A tag is never text in an action, a row or an event; see
[The tag](#27-the-tag-its-data-type-and-who-writes-it).

Rules:

- An address names no token. The action names the token; the same address in two tokens is
  two separate amounts.
- **An account's own balance** of a token is the address `{account, account, 0}` with no tag.
- Every other address is an **escrow** (see Escrow), including an address an account holds
  for itself under a kind (`{alice, alice, 16}`, a "pocket").
- **Only the trustee creates an address in its own namespace.** The "namespace" of an
  account is the set of addresses whose trustee it is. A row comes into existence by the
  trustee's own transfer into it, by the trustee's `setOrder`, or under the trustee's
  standing offer (`setOffer`). The one exception in form, not in principle, is an own
  balance, which its account opens with `accept`.
- A trustee must have accepted the token to open an escrow in its namespace. The service
  checks this where a row is opened by `setOffer`, by `setOrder`, or by the trustee's own
  transfer into an escrow. It makes no such check for the temporary escrow of a transfer that
  waits, whose trustee is the sender of that transfer (`core/src/actions.rs:851`).
- An account may be both trustee and beneficiary of addresses other than its own balance:
  see [Pockets](#26-pockets-several-separate-amounts-for-yourself).
- A tag needs a kind other than 0.

Refused as an address, with the words "not an address": an account number 0 as trustee or
beneficiary; a tag with kind 0; a kind from 4 to 15; kind 2 or 3 with two different accounts
or with a tag.

Example: `{exchange, alice, 16}` is what `exchange` keeps for `alice` under its kind 16.
`{alice, alice, 0}` is alice's own balance.

Stored in: `AddressTable`, one row per address that holds something or is kept open.
Source: `service/src/lib.rs:59`, `rust/psibase/src/services/tokens.rs:55`,
`core/src/ledger.rs:143`, `core/src/actions.rs:480` (`check_addr`); tests
`service/src/tests.rs:3914`, `rust/psibase/src/services/tokens.rs:1576`

### 2.5 Address type (`kind`)

The **address type** is the `kind` byte of an address. It says what the address is. Kinds
below 16 belong to the token rule itself; kinds from 16 up belong to whoever is the trustee.

| `kind` | Name | Address | What it is |
|---|---|---|---|
| 0 | none | `{a, a, 0}` | **a's own balance** |
| 0 | none | `{t, b, 0}`, t ≠ b | An escrow with no type |
| 1 | waiting | `{sender, receiver, 1, tag}` | A transfer that waits |
| 2 | unissued | `{issuer, issuer, 2}` | What may still be minted |
| 3 | retired | `{issuer, issuer, 3}` | What was destroyed |
| 4-15 | reserved | | Refused everywhere |
| 16-255 | the trustee's | `{t, b, kind[, tag]}` | Whatever the trustee means |

In detail:

- **0, own balance.** The funds an account can spend. Its row is opened by `accept` and is
  never removed. Its terms always let the account withdraw; two more bits say what happens
  to deposits by others (see Accepting a token).
- **1, waiting.** The temporary escrow of a transfer that waits for its receiver. The
  service makes it; a caller never names it as `to` ("this kind of address cannot be named
  here") and cannot open it with `setOrder`. Its tag is made by the service: it is the
  transfer's own number (see [the tag](#27-the-tag-its-data-type-and-who-writes-it)). Its
  terms are fixed: either party withdraws, and only the whole amount.
- **2, unissued.** Not a stored row. Its amount is the token's `max_issued` less `issued`.
  Only the issuer takes from it (that is a mint); nothing is ever put into it.
- **3, retired.** Not a stored row. Its amount is the token's `retired`. Funds arrive (that
  is a burn) and never leave, not even by the issuer.
- **16 to 255.** Tokens gives these no meaning and has no name for any caller's kind. The
  trustee decides what its kind 16 is, and fixes the terms by its offer or by its opening
  transfer. Two trustees may use the same number for different things.

**The kind has a type of its own: `Kind`.** On the chain a kind is one byte, in actions,
rows, events and keys, and a number in JSON. In the service's schema and in the SDK it is the
named type `Kind` (`psibase::services::tokens::Kind`, a transparent byte), not a bare `u8`:
`Address.kind`, `OfferKey.kind`, and the `kind` argument of `setOffer`, `getOffer` and
`baseSetOffer` are a `Kind`. A kind is an open byte (16 to 255 are each trustee's own
numbers), so it is not an enum; the four values the token service owns also have the enum
`KindName`, which the query service answers beside the byte (`AddressRow.kindName`, null for
a trustee's kind).

| Value | Name here | `Kind` constant (SDK) | `KindName` | `core/src/lib.rs` (`kind::`) |
|---|---|---|---|---|
| 0 | none | `Kind::NONE` | `None` (`"none"`) | `NONE` |
| 1 | waiting | `Kind::WAITING` | `Waiting` (`"waiting"`) | `WAITING` |
| 2 | unissued | `Kind::UNISSUED` | `Unissued` (`"unissued"`) | `UNISSUED` |
| 3 | retired | `Kind::RETIRED` | `Retired` (`"retired"`) | `RETIRED` |
| 4 to 15 | reserved | (no constant; `Kind::is_reserved`) | (none) | (no constant; refused) |
| 16 to 255 | the trustee's own | from `Kind::FIRST_FREE` (16); `Kind::own(n)` is 16 + n | (none) | from `FIRST_FREE` (16) |

A service that holds funds for others declares its kinds with `Kind::own(n)`. The other
bytes of the interface have named types in the same way: a transfer's flags `TransferFlags`,
a row's terms `Terms` and orders `Orders`, a token's settings `TokenSettings`, and the groups
of actions it routes to its issuer `Proxies`. Each is one byte on the chain and a number in
JSON; their bits are in [Types of the service](#46-types-of-the-service).

Source: `rust/psibase/src/services/tokens.rs:415` (`Kind`), `:490` (`KindName`),
`core/src/lib.rs:66`, `core/src/actions.rs:480`, `core/src/actions.rs:851` (the
tag of a waiting transfer), `service/src/chain.rs:462`

### 2.6 Pockets: several separate amounts for yourself

Yes: an account can hold several separate amounts of one token for itself. An address has
four parts, so besides its own balance `{me, me, 0}` an account can open any number of
addresses `{me, me, kind, tag}` with a kind from 16 up: one account as both trustee and
beneficiary. This document calls such an address a **pocket**; the wallet calls it a
sub-account. `{me, me, 16, <checking>}` and `{me, me, 16, <savings>}` are two rows with two
amounts.

What a pocket is, exactly:

- **It is an escrow**, by the rule that every address other than the own balance is one. Its
  trustee and its beneficiary are the same account, so that account alone moves the funds
  (and the issuer, by its right, as on any address).
- **The chain stores no name** for a kind or for a tag. The wallet's rule: THE NAME IS THE
  TAG. A sub-account's name is a name as a token's name is (1 to 18 characters `a`-`z`,
  `0`-`9` and `-`, a letter first, no two hyphens together), and its tag is the name's
  64-bit code (`psio::compress_name::name_to_number`; `Tag::of_name` in the SDK,
  `tag_of_name` in the client API). So the name is read back from the ledger on any device,
  with nothing kept beside it. The wallet uses two kinds, 16 for a pocket kept when empty
  and 17 for one removed with its last unit (`client-plugin/api/src/lib.rs:350`, the
  constants `sub_account::KEPT` and `sub_account::PASSING`). Another wallet or service may
  use other kinds and tags; a tag that is no name's code is listed by its number.
- **How one is opened.** By the account's own transfer into it, like any escrow its trustee
  opens. The account must have accepted the token. The terms are fixed at that moment: those
  the transfer states in `terms`; or, with `terms` 0, both may withdraw (3); or, if the
  account has an offer for that kind (`setOffer`), the offer's.
- **Its terms.** Usually 3 (trustee and beneficiary may withdraw, any part), or 35 to keep
  the row when it is empty (3 + 32). Others cannot deposit unless the terms have bit 4.
- **How it is emptied.** By the account's transfer back to its own balance, or to anywhere
  else. An emptied pocket's row is removed, unless its terms keep it at zero.
- **What it is not.** A pocket has no arrival setting (nothing sent to it ever waits), it is
  not counted in the token's statistics when funds move between it and the own balance, and
  `getBalance` does not include it.

Worked example. Alice has accepted token 7 and has `100.0000` in her balance. The tag for
"savings" is the code of that name, a 64-bit number, written `code("savings")` below
(`Tag::of_name("savings")`).

```
alice: tokens.transfer(token_id: 7,
                       from: {alice, alice, 0},
                       to:   {alice, alice, 16, code("savings")},
                       amount: 600000, memo: "", data: [], flags: 0, terms: 35)
```

The row does not exist and alice offers nothing for kind 16, so her own transfer opens it
with the terms she states, 35. The chain now holds `{alice, alice, 0}` with 400000 and
`{alice, alice, 16, code("savings")}` with 600000, terms 35. One `Transferred` event, to
alice. `getBalance(7, alice)` answers 400000; `getEscrow(7, {alice, alice, 16,
code("savings")})` answers `{600000, 35, 0, true}`.

Taking part of it back:

```
alice: tokens.transfer(token_id: 7,
                       from: {alice, alice, 16, code("savings")},
                       to:   {alice, alice, 0},
                       amount: 100000, memo: "", data: [], flags: 0, terms: 0)
```

The wallet does the opening as two actions in one transaction: `setOffer(7, 16, 35)` and
then the transfer with `terms` 0, which opens the row under her own offer with the same
result (`client-plugin/src/plugin.rs:3170`). Note that an offer is for any beneficiary: while
alice offers kind 16, another account's deposit can open `{alice, other, 16}` on those
terms.

Checked against: `core/src/actions.rs:933` (a row its trustee opens with no offer opens with
the stated terms; the trustee and the beneficiary always deposit), `core/src/ledger.rs:251`
(removal), `core/src/stats.rs:61` and its test `core/src/stats.rs:196` (one sub-address to
another is counted nowhere); tests `core/src/proxies.rs:1967`,
`service/src/issuer_tests.rs:2051` (the opening transfer with stated terms).

### 2.7 The tag: its data type and who writes it

A tag is one 64-bit number. **0 means "no tag", and there is no other "none".** A tag needs
a kind other than 0. The number is the trustee's to choose and the token service gives it no
meaning: a counter, an id of the trustee's own, the code of a name, eight bytes of a hash.
The type is `Tag` (`psibase::services::tokens::Tag(pub u64)`, with `Tag::NONE`).

A tag is never text in an action, a row or an event. Its forms:

| Place | Form |
|---|---|
| The rules (`core/src/ledger.rs`, `Addr.tag`) | `u64`; 0 means no tag |
| Actions, UI events, the merkle event (`Address.tag`, PSSZ) | 8 bytes, little-endian |
| A key (`AddressTable`, `ByTrusteeTable`) | 8 bytes, big-endian |
| The rows' values | `u64` |
| A log entry (`StoredTransfer.from`, `.to`, PSSZ) | 8 bytes, little-endian, inside the 25 bytes of each address |
| Text: JSON, a GraphQL query or answer written as text, a cursor | Its DECIMAL digits in a string, always (`"0"` for none, `"17293822569102704647"`), as an amount is written: most tags are above 2^53, and a reader is never given sometimes a number and sometimes a string. Read back from such a string only (digits, no sign, no leading zero but `"0"` itself). Never hex, never a name. In a cursor the digits stand bare (`7/alice/16/0`) |
| pql (the scalar `Tag`) | 8 bytes |

**How a tag is shown to a person** is not the service's business. The client API has the
one rule the wallet's pages, links and terminal use (`tag_name(tag, kind, own_pocket)` and
`tag_text(tag, kind, own_pocket)`, read back by `tag_of_text`): nothing for no tag; A NAME
ONLY AT THE USER'S OWN SUB-ACCOUNT (trustee and beneficiary both the user, kind 16 or 17,
and the tag the code of a name: "savings"); everywhere else the number in decimal digits.
An app's tag (an exchange's market 3, an escrow's ticket 8, a waiting transfer's number) is
that app's number and is shown as a number, whatever word it happens to be the code of:
many small numbers are some word's code. `Tag::name()` and `Tag::of_name(text)` in the SDK
are the bare coder, not this rule.

Who writes tags today, and what the number is:

| Writer | The number | Where |
|---|---|---|
| Tokens, for a transfer that waits | The transfer's own number, below | `core/src/actions.rs` (`arrive`), `service/src/chain.rs` (`sequence`) |
| The wallet, for a pocket | The code of the pocket's name | `client-plugin/api/src/lib.rs:397` |
| `Hosts` | A host's account number | `packages/user/Hosts/service/src/lib.rs:675` |
| `Escrow`, for a deal | The ticket's number, which Escrow counts itself (never 0, never given twice); the buyer's funding address is tagged with the buyer's own 32-bit seed | `packages/user/Escrow/core/src/lib.rs:397` (`take_number`), `:76` |

(`Bridge` builds addresses with a tag, `packages/user/Bridge/service/src/chain.rs:47`;
how it makes the tag was not read. Other packages that build addresses use no tag.)

**The tag of a transfer that waits** is made by the service and by nobody else. It is the
transfer's own number (`Seq`): the number the transfer took from the chain's sequence
(`psibase::get_sequence`), which is also the key of the transfer's entry in the history
log and the number the action returns. The waiting address is `{sender, receiver, 1,
number}`. A number is `(the block's time in seconds << 32) | (root << 24) | count`, where
`count` is how many numbers were given in the block before it; it is unique for the life of
the chain and a later transfer has a larger one. So the tag cannot be known before the
transfer runs, and **two transfers alike in everything, also in one transaction, wait as
two rows**, each taken or sent back by itself. Because the tag is the entry's key, a
waiting row's sender's memo is read with the row (`AddressRow.transfer`), with no search.

Source: `rust/psibase/src/services/tokens.rs:155` (`Tag`), `core/src/ledger.rs:143`,
`service/src/chain.rs` (`sequence`), `core/src/log.rs` (`Seq`), `service/src/tables.rs:219`,
`core/src/events.rs:270` (`put_addr`), `client-plugin/api/src/lib.rs:440` (`tag_text`),
`:454` (`tag_of_text`); tests `rust/psibase/src/services/tokens.rs:1614`, `:1648`,
`service/src/tests.rs:1341`

### 2.8 What a row costs, in bytes

Every member below has a fixed size. The address row's sizes are asserted by a chain test;
the others are computed from the declared types unless a test is cited.

*An address row* (`AddressTable`): one per balance, escrow, pocket or waiting transfer.

| Part | What it is | Bytes |
|---|---|---|
| Stored key | The service and the table, 10; the index, 1; `beneficiary` 8, `token` 4, `trustee` 8, `kind` 1, `tag` 8 | 40 |
| Stored value | One byte, then the row's 39: `beneficiary` 8, `trustee` 8, `kind` 1, `token` 4, `tag` 8, `amount` 8, `terms` 1, `orders` 1 | 40 |

So an address row is 80 bytes with its key, whatever the address, and is billed as 117
bytes (80 + 12 + 80 × 80 / 256) (`service/src/tests.rs:3904`, `:3739`). Before the tag
became one 64-bit number the row was measured at 48 + 48 bytes. Only 10 bytes of the value
(`amount`, `terms`, `orders`) are not already in the key. A row whose trustee and
beneficiary differ also has one entry in the by-trustee display index, in the write-only
database and not charged: 70 bytes, a key of 40 and a value of 30, by the comment of the
same test (`service/src/tests.rs:3736`; it was measured at 48 + 38 before); no test asserts
the two parts.

*A token's record* (`TokenTable`): one per token.

| Part | Members | Bytes |
|---|---|---|
| Key | `id` 4 (the record has no second key) | 4 |
| Value | `id` 4, `precision` 1, `flags` 1, `proxies` 1, `may_proxy` 1, `issuer` 8, `max_issued` 8, `cancelled` 4, `transfers` 8, `volume` 16, `moves` 8, `moved` 16, `holders` 4, `day` 2 | 82 |

The record lost its `symbol` (8 bytes) and its second key by symbol, and each of its two
volumes is one 128-bit member where it was two 64-bit halves (the same 16 bytes). Before
this change the record was measured, as the node stores it, at 15 bytes of key and 91 of
value, with a second-key entry of 23 and 5: a token in all (record, second key, totals;
unnamed, no icon) was 170 bytes. The new record is not re-measured yet.

*A token's totals* (`TotalsTable`): key `token` 4; value `token` 4, `issued` 8, `retired` 8
= 20 bytes (measured before this change: key 15, value 21).

*A token's name* (`NameTable`): one more row for a named token, of fixed size now: `token`
4, `issuer` 8, `name` 8, and the one byte every row's value begins with, 21 bytes of value,
which a chain test states (`service/src/tests.rs:3912`). Its second key is `issuer` 8,
`name` 8. (Before, the name was two texts and the row and its second key were of any
length.) As the node stores it, with the keys' prefixes: the row is 15 + 21 = 36 bytes and
its second-key entry 27 + 5 = 32, 68 bytes in all, stated by the same test. These 68 bytes
are never freed: a name's row outlives its token (see [NameTable](#nametable)).

*A token's icon* (`IconTable`): one more row for a token with an icon: `token` 4, `handle`
36, and the one byte, 41 bytes of value, which a chain test states
(`service/src/tests.rs:4274`). As the node stores it: not re-measured yet.

*A transfer's log entry* (`service/src/history.rs`): written by every transfer, in the
service's main state, raw (not through `#[table]`: a value does not repeat its key). The
key bytes are the service's number 8, the table's number 2, the index's number 1, then the
key's members big-endian. The value sizes are computed from the declared types; a chain
test states them (`service/src/history_tests.rs`,
`the_log_row_and_its_index_entries_are_these_bytes`).

| Table | # | Key members | Key bytes | Value | Row | Billed |
|---|---|---|---|---|---|---|
| `Log` | 100 | `seq` | 19 | The packed entry: a transfer with no memo and no data 76 (each byte of memo and data one more, up to 412); a token change 22; a swept row 46 | 95 / 41 / 65 | 142 / 59 / 93 |
| `ByAccount` | 101 | `account, seq` | 27 | Empty | 27 | 41 |
| `ByAccountToken` | 102 | `account, token, seq` | 31 | Empty | 31 | 46 |
| `ByToken` | 103 | `token, seq` | 23 | Empty | 23 | 37 |
| `PairHead` | 104 | `a, b` (a < b) | 27 | The number of the pair's newest linked transfer, 8 bytes | 35 | 51 |

A `PairHead` row and a link in the `Log` row are written only by a transfer that touches a
row whose terms have bit 8 (the trustee links the row's transfers by counterparty; see
[Terms](#213-terms)). A transfer that touches no such row reads and writes nothing of
them, and its bytes are as before. Measured on a chain: a linked transfer between two
accounts whose pair has a chain is 13 bytes more in its `Log` row (89 for 76: 4 of framing
and 9 for the link: which pair, 1 byte, and the number of the pair's transfer before it,
8) and is billed 339 for 316; each further pair of the same transfer is 9 bytes more; the
first transfer of a pair also writes the pair's head row, 51 billed bytes more, once. A
linked transfer reads the head row of each of its pairs once and writes it once.

"Billed" is the storage curve applied to each row, `n + min(136, 12 + n × n / 256)`. A
transfer writes one `Log` row, and one `ByAccount` and one `ByAccountToken` row for each
distinct account among the trustees and beneficiaries of its two addresses (1 to 4
accounts). A transfer between two own balances (two accounts) with no memo and no data:
95 + 2 × 27 + 2 × 31 = **211 bytes in 5 rows, billed as 316**. With four distinct accounts:
327 bytes in 9 rows. Where the token keeps a history for its issuer (`setHistory`), one
`ByToken` row more: 23 bytes, billed 37.

**Who pays, and who is credited.** The rows are in the main state, so they are billed to
the transaction that makes the transfer (its payer), like the address rows. The bytes of an
expired entry are credited to the transaction that removes it: the next transfer's (each
new entry removes up to two expired ones) or `cleanLog`'s caller's. They are not credited
to whoever wrote the entry. (This is phase 1 of gofractally/psibase#2582: the log is in the
main state and is written by the transfer itself. Phase 2 moves the same rows to an index
service.)

*A token's day* (`DayTable`): one row for each day on which the token moved, written by the
first counted movement of a later day, whose transaction pays for it. Key `token` 4, `day`
2; value `token` 4, `day` 2, `transfers` 8, `volume` 16, `moves` 8, `moved` 16, `holders` 4,
`issued` 8, `retired` 8, and the one byte every row's value begins with: 75 bytes; with its
key 92, billed 137 (computed, not measured).

So what a balance costs an account is one address row; a payment that waits costs its
sender one more row and one index entry until it is taken; a pocket costs one row; and
every transfer costs its payer its log rows.

Source: `service/src/tables.rs:207` (`AddressRow`), `service/src/tables.rs:52`
(`TokenRecord`), `service/src/tables.rs:459` (`TotalsRow`), `service/src/tables.rs:296`
(`ByTrusteeRow`), `service/src/tables.rs:427` (`NameRow`), `service/src/tables.rs:175`
(`IconRow`), `service/src/history.rs` (the log's tables, `INDEX_DB`), `service/src/tables.rs`
(`DayRow`)

### 2.9 Balance

"Balance" always means an account's **own balance**: the amount at `{account, account, 0}`.
`getBalance(token_id, account)` answers it. An account that has not accepted the token has
no balance row; `getBalance` answers 0 for it.

What others keep for an account (escrows it is the beneficiary of) is not part of its
balance. The service stores no per-account totals: a reader adds up the rows it reads.

For every token, at every moment: **the sum of all address rows = `issued` - `retired`**, and
unissued = `max_issued` - `issued`. The tests check this after every action
(`core/src/rules.rs:2743`).

### 2.10 Transfer

A **transfer** is the one action that moves funds:
`transfer(token_id, from, to, amount, memo, data, flags, terms)`. It is judged in two halves
that do not know of each other.

**May the funds leave `from`?** In this order:

1. A frozen address gives up nothing (except to the issuer acting by its right).
2. The sender must be allowed to take: it is the trustee and the row's terms let the trustee
   withdraw; or it is the beneficiary and the terms let the beneficiary withdraw; or it is
   the token's issuer and the token has not denied it the right (unrecallable).
3. The amount must be there, and must be the whole amount if the row is all-or-nothing
   (the issuer acting by its right may take a part).

**What happens when they arrive at `to`?** Exactly one of: they **land** (they are at `to`),
they **wait** (they are in a temporary escrow, see below), or the transfer is **refused**
and nothing moved.

| `to` is | Sent by | Result |
|---|---|---|
| Frozen | Anyone but the issuer | Refused |
| Own balance of X | X, or from an address X was trustee of | Lands |
| Own balance of X, X rejects | Anyone else | Refused |
| Own balance of X, X accepts, no wait flag | Anyone else | Lands |
| Own balance of X, otherwise | Anyone else | Waits |
| Retired | Anyone who may take from `from` | Lands |
| An escrow that exists | Its trustee or beneficiary | Lands |
| An escrow that exists | Anyone else | Lands if its terms let others deposit |
| An escrow that does not exist | See [Escrow](#212-escrow) | Opens, or refused |
| Kind 1 or kind 2 | Anyone | Refused |

Three more rules complete the table. Funds land in an own balance only if that balance
exists (its account accepted the token); otherwise even the account's own claim is refused
with "the account has not accepted this token". A stranger's deposit into an escrow that its
beneficiary could withdraw is refused if the beneficiary rejects the token. A transfer with
the wait flag into an escrow or to retired is refused ("an escrow cannot acknowledge a
transfer").

`canReceive(token_id, from, to)` answers the second half without moving anything: 0 fail, 1
land, 2 wait.

**Every transfer has a number.** Once the built-in rule is known to run, and before any row
is read, the transfer takes one number from the chain's sequence (`Seq`). The action
returns it. It is the key of the transfer's entry in the [history log](#the-history-log),
the `seq` of its `Transferred` event, the cursor of every list of history and, where the
transfer waits, the tag of the address it waits at. A later transfer has a larger number,
and the number's high 32 bits are the time of its block in seconds. A transaction that
fails gives its numbers back. A proxied transfer that the issuer's service did itself takes
no number: the action returns `Seq::NONE` (0).

Source: `core/src/actions.rs:807` (`leave`), `core/src/actions.rs:933` (`arrive_at`),
`core/src/actions.rs:1060` (`transfer`); tests `core/src/rules.rs:398`,
`core/src/rules.rs:592`

### 2.11 Accepting a token, the arrival setting, and waiting

Two different acts are easy to confuse. They have two names.

**Accepting the token** (`accept(token_id)`): once per account and token. It means "I agree
to this token's issuer's terms", and it is what lets the account hold the token at all. It
opens the account's own balance row, empty. The row is never removed: its existence is the
record of the acceptance. Creating a token accepts it for its issuer.

**The arrival setting** (`setState(token_id, state)`): what happens from now on when
somebody else sends this token to the account's own balance.

| `state` | Name | A deposit by another account |
|---|---|---|
| 0 | ask | Waits until the account takes it. The default |
| 1 | accept | Lands at once (unless the sender asked to wait) |
| 2 | reject | Is refused: "the receiver rejects this token" |

An account that has not accepted the token has no setting: everything sent to its balance
waits, and it can take none of it until it accepts.

**A transfer that waits** is held in a temporary escrow `{sender, receiver, 1, tag}`: the
sender keeps it for the receiver. It ends by one more ordinary transfer out of that escrow,
always of the whole amount:

| Who | Transfer | Usual name |
|---|---|---|
| The receiver | escrow → receiver's own balance | Accept the payment |
| The receiver | escrow → sender's own balance | Refuse, send back |
| The sender | escrow → sender's own balance | Cancel, take back |

So a payment that waits and is then accepted is **two transfers**, each with its own memo
and its own events. The temporary escrow's address links them: it is `to` in the first event
and `from` in the second. (Two transfers alike in every particular inside one transaction
share one escrow row and so one address; and a `freeze` or a `setOrder` on the escrow names
the address in an `OrdersSet` event.)

A sender can also ask for a wait where the transfer would have landed: transfer flag 2
(see the `flags` of a transfer).

Stored in: the own balance's row (`AddressTable`; the arrival setting is two bits of its
`terms`), and one `AddressTable` row per waiting transfer. Changed by: `accept`, `setState`,
`transfer`.
Source: `core/src/actions.rs:1222`, `core/src/actions.rs:1320`; tests
`core/src/rules.rs:709`, `core/src/rules.rs:781`, `core/src/rules.rs:2541`

### 2.12 Escrow

An **escrow** is any address other than an own balance: funds that a trustee keeps for a
beneficiary, on terms fixed when the escrow opens. An escrow is not a contract object with a
state machine. It is one row: an amount, the terms, the orders. Everything an "escrow
service" does is built from four pieces:

1. **The address** names who keeps the funds, for whom, under which of the trustee's kinds,
   and (by the tag) for which deal.
2. **The terms** say who may take funds out (trustee, beneficiary, both), whether others may
   pay in, whether the row stays when empty, and whether funds leave only whole.
3. **Opening**: an escrow row is opened only by an act of its trustee:
   - the trustee's own `transfer` into it. If the trustee offers nothing for the kind, the
     row opens with the `terms` that transfer states, or with "both may withdraw" (3) if it
     states none;
   - the trustee's `setOrder(token, address, false, terms)`, which opens it empty with no
     standing order on it (the terms must have the bit that keeps the row at zero, 32);
   - the trustee's `setOrder(token, address, true, terms)`, which opens it empty, before it
     is funded;
   - the trustee's **offer** (`setOffer(token, kind, terms)`): a public, standing statement
     "anyone may open an escrow of this kind with me as trustee, on these terms". Under an
     offer the beneficiary's deposit opens the row, and a stranger's deposit does too if the
     offered terms let others deposit. The row always opens with the offer's terms.
4. **Transfers** in and out, by the ordinary rule.

Typical shapes, all of them only terms:

| Shape | Terms (bits) | Who takes out | Used for |
|---|---|---|---|
| Two-way | 1+2 = 3 | Either party, any part | An exchange balance |
| Held by the trustee | 1 | The trustee only | Funds held for a deal |
| Prepaid, one way | 1+4+32 = 37 | The trustee; anyone pays in | Prepaid fees |
| Waiting transfer | 1+2+64 = 67 | Either party, whole only | Made by the service |

The issuer's rights apply to escrows as to balances: unless the token denies them, the issuer
can take from and freeze any escrow of its token.

A worked escrow between a buyer, a seller and an agent is in the
[tutorial](#35-an-escrow-between-buyer-seller-and-agent).

Stored in: `AddressTable` (the row), `OfferTable` (offers), `ByTrusteeTable` (a display list
of what each trustee keeps for others).
Source: `core/src/actions.rs:933`, `core/src/actions.rs:1425`; test
`core/src/rules.rs:1259`

### 2.13 Terms

**Terms** are one byte stored in the row of an address. They say what the address is. They
are fixed when the row opens and never change, with one exception: bits 4 and 16 of an own
balance are its account's arrival setting and change with `setState`.

| Bit | Value | Name in the source | Set means |
|---|---|---|---|
| 0 | 1 | `TRUSTEE_WITHDRAWS` | The trustee may take funds out |
| 1 | 2 | `BENEFICIARY_WITHDRAWS` | The beneficiary may take funds out |
| 2 | 4 | `ANYONE_DEPOSITS` | Others than the two may pay in |
| 3 | 8 | `LINKS` | The trustee links this row's transfers by counterparty |
| 4 | 16 | `REFUSES` | Own balance only: others' deposits are refused |
| 5 | 32 | `KEEP_ZERO` | The row stays when it is empty |
| 6 | 64 | `ALL_OR_NOTHING` | Funds leave only as the whole amount |

Bit 7 (128) is not used.

- **Bit 8, `LINKS`**, is a trustee service's choice for its rows (an exchange, a bridge),
  made when the row opens, as its other terms are. Each transfer in or out of such a row is
  put on the **chain** of the pair (the row's trustee, each other account among the two
  addresses' trustees and beneficiaries): the transfer's log entry names the number of the
  pair's transfer before it, and the pair's head row names the newest. The trustee, and the
  other account, then read their transfers with each other newest first without going
  through anything else (`transfersIn` with a counterparty). One chain serves both accounts
  of a pair. A move between two rows of one trustee, `{ex, P}` to `{ex, Q}`, is on the
  chains of (ex, P) and (ex, Q) and on none of (P, Q). An own balance never has the bit,
  so a transfer between two own balances is on no chain. The transfer's payer pays for
  the link (see [What a row costs](#28-what-a-row-costs-in-bytes)).

- On an **own balance**, bits 1 and 2 are always set; bit 4 is "accept", bit 16 is "reject",
  neither is "ask".
- An **offer**, and terms given to `setOrder` or stated by a trustee's opening transfer, must
  have at least one of bits 1 and 2 and no bit other than 1, 2, 4, 8, 32, 64. Otherwise: "no
  such escrow terms". (Funds nobody could take out would be destroyed without being counted
  as retired.)
- "Others may pay in" is about deposits only. A stranger never takes funds out.
- "All or nothing" constrains what leaves, never what arrives.
- **No stored row has terms 0.** That is why 0 can mean "nothing stated" in `transfer`.

**The argument called `terms`** appears in four actions, with related meanings:

| Action | `terms` is | A special value |
|---|---|---|
| `transfer`, `baseTransfer` | The terms the sender *expects* at `to` | 0: nothing stated |
| `setOffer`, `baseSetOffer` | The terms the trustee offers for a kind | none: withdraw |
| `setOrder`, `baseSetOrder` | The terms a row *opens* with | none: offer's, else 3 |

In `transfer`, a stated `terms` has one reading for every sender: "the terms this transfer
expects the destination escrow to have, creating it so if the sender is the one who creates
it". If the escrow exists with other terms, or would open under an offer with other terms,
the transfer is refused with "the address's terms are not the terms the depositor expects".
This protects a depositor: what the app showed it is what it gets. `terms` is not looked at
when `to` is an own balance or the retired address.

Source: `core/src/lib.rs:81`, `core/src/actions.rs:1396` (`check_terms`),
`core/src/actions.rs:1015`; tests `core/src/rules.rs:2049`, `core/src/rules.rs:2099`

### 2.14 Orders

**Orders** are a second byte stored in the row of an address: the bits that change during the
row's life, each set and cleared by one named party.

| Bit | Value | Name in the source | Who sets it | Set means |
|---|---|---|---|---|
| 0 | 1 | `TRUSTEE_PROVES` | The trustee | Its standing order |
| 1 | 2 | `BENEFICIARY_PROVES` | The beneficiary | Its standing order |
| 2 | 4 | `FROZEN` | The token's issuer | Frozen |

- A **standing order** (`setOrder`) means: every transfer *out of* this address emits a
  merkle event (see Receipts), whoever makes the transfer. It does not cover transfers into
  the address.
- **Frozen** (`freeze`) means: nothing arrives and nothing leaves, for everybody but the
  issuer acting by its right. A transfer to a frozen address is refused, never left waiting.
- A transfer never changes orders.

**The argument called `on`** (in `setOrder` and `baseSetOrder`) is the new value of the
sender's own standing-order bit on that address: `true` sets it, `false` clears it. The
trustee's call changes bit 1, the beneficiary's bit 2, and an account that is both (its own
balance or pocket) changes both. `on = true` on an address with no row is also how a trustee
opens an escrow before it is funded.

**When a row is removed.** A row is removed when it is empty (amount 0), unless: it is an own
balance (never removed); its terms have "kept when empty" (32); it is frozen; or it has a
standing order. A waiting transfer's escrow is removed when taken, even with a standing
order.

Source: `core/src/lib.rs:124`, `core/src/ledger.rs:251` (the removal rule),
`core/src/actions.rs:1425`; tests `core/src/rules.rs:2307`, `core/src/rules.rs:2433`

### 2.15 Memo, `data`, and the `flags` of a transfer

**`memo`** is text for people: what the payment is for. At most 80 bytes of UTF-8 (which may
be fewer than 80 characters). It may be empty.

**`data`** is bytes for programs: structured information for the page or the service that
reads the transfer (an order number, a ticket id). It is empty, or at most 256 bytes of
**pjson** (the binary JSON encoding of the PSIO library). The service checks that it is well
formed and nothing else; it never reads it.

**Where they live.** Both are in the transfer's entry in the history log, under the
transfer's number, and in no other row: no address row holds them. They are also in the UI
event `Transferred`, which is streamed to the accounts of the two addresses and stored
nowhere. (Where the transfer is proven they are also in the public merkle record.) The log
keeps an entry 18 months; after that the memo and the data are gone. A transfer that waits
and is then accepted has two memos and two `data` values, one per transfer.

**How a waiting transfer's memo reaches the receiver.** The waiting row holds only an
amount, but its tag is the number of the transfer that sent it, which is the key of that
transfer's log entry:

1. A page that is open when the payment is sent gets the memo in the `Transferred` event
   itself (`plugin/src/logic.rs`, `keep_memos`).
2. A query that reads the waiting row asks for `transfer { memo data by }` on it
   (`AddressRow.transfer`): one read by key beside the row. It resolves only for a row of
   kind 1; a row of any other kind answers null, whatever its tag.
3. The wallet's plugin asks for the transfers of the waiting rows it holds in one query,
   `transfers(user, seqs)`, with each row's tag as a number (`plugin/src/logic.rs`,
   `sent_memos_query`).
4. The entry that ends a waiting transfer (taken, sent back) names the one that sent it:
   `Transfer.waited`.

Limits: the memo is at most 80 bytes; `transfers` takes at most 100 numbers
(`MAX_MEMOS`); the asker must be a party of the transfer; and an entry older than 18
months is gone, so a transfer that waited longer has its row and its funds and no memo.

**`flags`** is one byte of the sender's wishes for this transfer:

| Bit | Value | Name | Set means |
|---|---|---|---|
| 0 | 1 | `PROVE` | Emit a merkle event for this transfer |
| 1 | 2 | `WAIT` | Wait for the receiver even if it would land |
| 7 | 128 | `BY_ISSUER` | In events and log entries only; never accepted from a caller |

- Any other bit, and 128 from a caller, is refused: "no such transfer flags".
- `WAIT` is only meaningful when `to` is an own balance. With `to` an escrow or retired the
  transfer is refused: "an escrow cannot acknowledge a transfer".
- `BY_ISSUER` appears as the `flags` of a `Transferred` event that the issuer of a proxied
  token reported itself (`issuerEvent`). Such an event is an entry of history; no balance of
  this service changed.

Other bytes called `flags` in the interface are different things:

| Where | What it is |
|---|---|
| `transfer(.., flags, ..)` | The transfer flags above |
| `Transferred.flags`, `Transfer.flags` (a log entry) | The same, as sent; or 128 |
| `TokenRow.flags`, `TokenCreated.flags` | The token's settings (see Token settings below) |
| `createWith(.., settings, ..)` | The token's settings, under their clearer name |

Source: `core/src/lib.rs:47`, `core/src/lib.rs:139`, `core/src/actions.rs:1063`,
`service/src/chain.rs:452` (what "well formed" means); test `core/src/tests.rs:146`

### 2.16 Token settings (the token's `flags`)

A token's **settings** are one byte in its record (`TokenRow.flags`). Three of them are
rights the issuer has given up; each can be turned on and never off again. One is fixed
when the token is created. One goes on and off.

| Bit | Value | `TokenSettings` constant | Name | Set means |
|---|---|---|---|---|
| 0 | 1 | `UNRECALLABLE` | unrecallable | The issuer takes nothing by right |
| 1 | 2 | `UNFREEZABLE` | unfreezable | The issuer no longer freezes |
| 2 | 4 | `UNCANCELLABLE` | uncancellable | The issuer cannot cancel the issuance |
| 3 | 8 | `KEEPS_HISTORY` | keeps history | The issuer keeps a list of every transfer of the token |
| 4 | 16 | `ISSUER_SEES_ALL` | issuer sees all | The issuer reads everything |

- **unrecallable**: the issuer moves funds only as any other party does, and a freeze binds
  it like anyone. Clear (the default), the issuer may transfer from any address of the
  token, whatever its terms say and frozen or not, and may deposit into any escrow.
- **unfreezable**: the issuer may still *un*freeze, so nothing stays frozen for ever.
- **issuer sees all**: given at creation (`createWith` with 16) or never, and never taken
  off. Set, the issuer is answered about every address of the token, is sent every transfer
  event of it, and can list its holders by query.
- **keeps history**: only on a token whose issuer sees all. While it is on, every log entry
  of the token (transfer, sweep, change) is also listed for the issuer, and the issuer reads
  the list with the query `tokenHistory`. The issuer turns it on and off with
  `setHistory(token_id, on)`, or gives it at creation together with 16. Entries are listed
  from the moment it is on, never the ones before; turning it off removes none, and the
  list is read only while it is on. Each listed entry costs its payer one more row (23
  bytes, billed 37).

A setting is named by its bit's **value** everywhere: in the record's `flags`, in
`createWith`'s `settings`, and in `setTokenConf(token_id, setting)`, which takes the values
to turn on (1, 2, 4, or several together: 3, 5, 6, 7). There is no argument that turns a
setting off. 16 is refused by `setTokenConf` ("this setting is fixed when the token is
created"); 8 is refused ("this setting is turned on and off with setHistory"); 0 and any
other bit are refused ("no such setting"). 8 without 16 is refused at creation and by
`setHistory` ("only a token created to let its issuer see all keeps a history for its
issuer"). The type of the byte is `TokenSettings`.

A plain `create` gives a token with no setting: the issuer has all three rights, does not
see all and keeps no history.

Source: `core/src/lib.rs:215`, `core/src/actions.rs:1593`,
`rust/psibase/src/services/tokens.rs:607` (`TokenSettings`); tests `core/src/tests.rs:263`,
`service/src/tests.rs:4511`

### 2.17 Mint and burn as conventions

- **Mint** is a transfer whose `from` is `{issuer, issuer, 2}` (unissued). The action
  `mint(token_id, amount, memo)` is that transfer into the issuer's own balance. Only the
  issuer may take from unissued, and no more than `max_issued` less `issued`. To issue
  straight to another address, the issuer calls `transfer` with the unissued address as
  `from`.
- **Burn** is a transfer whose `to` is `{issuer, issuer, 3}` (retired). The action
  `burn(token_id, amount, memo)` is that transfer from the sender's own balance. Nothing ever
  leaves retired.

Both emit the ordinary `Transferred` event, followed by the public `Supply` event with the
token's new totals. There is no separate mint or burn event: a mint is a `Transferred` whose
`from` has kind 2, a burn one whose `to` has kind 3.

Source: `core/src/actions.rs:284`, `core/src/actions.rs:304`; test
`core/src/rules.rs:2912`

### 2.18 Receipts: the merkle event and the three bits that ask for it

A **merkle event** is a record of a transfer placed in the block's event tree by the `merkle`
service, so that the transfer can be **proven** to someone outside this chain (another
chain, a relayer) with a short proof. It is the service's receipt.

A transfer emits one merkle event, named `proven`, when any of three bits is set:

1. the transfer's own flag `PROVE` (1);
2. the trustee's standing order on the row the funds *leave* (`orders` bit 1);
3. the beneficiary's standing order on that row (`orders` bit 2).

The record carries the token, both addresses, the amount, the memo and the data. It is stored
under a key made of the token and the two beneficiaries (`proof_key`), and kept 30 days
(`PROOF_DAYS`).

**A merkle event makes the transfer public.** Anyone who names the key is given the record
and its proof without signing in. By contrast the `Transferred` event of a transfer, which
carries the same particulars, is for the accounts of its two addresses (and for the issuer
of a token whose issuer sees all). The other events a transfer can cause, `Supply` and
`DayClosed`, are public but carry totals only.

A proof is of a movement, not of a balance. Whether the funds can later be taken back
depends on the terms of the address they arrived at and on the token's settings (the issuer
of a token that is not unrecallable can still take them, by a later transfer with its own
events).

To have the *acceptance* of a waiting transfer proven without the receiver doing anything,
the sender sets its standing order on the temporary escrow (`setOrder`; the sender is its
trustee) before the receiver takes it. For a person's wallet that is a second transaction:
the escrow's tag is the transfer's number, which the chain gives when the transfer runs, so
a signed transaction cannot name the escrow in advance. (A service that sends the transfer
has the number as the action's return value and can do both in one transaction.) The
service's test does it in a later transaction.

Source: `core/src/actions.rs:1200`, `service/src/chain.rs:496`, `service/src/lib.rs:269`;
tests `core/src/rules.rs:2269`, `core/src/rules.rs:2624`, `service/src/tests.rs:3041`

### 2.19 Issuer overrides (proxied tokens)

A token can be created with the right to **proxy**: to have groups of its actions ask the
issuer's own service first. This lets a custom token (a fee on every transfer, an allow-list
of holders, balances kept in the issuer's own tables) work with every wallet and app that
speaks the ordinary interface.

Two bytes in the token's record, with the same bits:

| Bit | Value | Group | Actions asked | The issuer's handler |
|---|---|---|---|---|
| 0 | 1 | transfer | `transfer`, `burn` | `onTransfer` |
| 1 | 2 | accept | `accept` | `onAccept` |
| 2 | 4 | set-up | `setOrder`, `setOffer` | `onSetOrder`, `onSetOffer` |
| 3 | 8 | read | `getBalance`, `getEscrow` | `onRead` |

- `may_proxy`: the groups the issuer *may* proxy. Given at creation (`createWith`); it only
  ever loses bits (`giveUpProxy`).
- `proxies`: the groups that ask the issuer *now*. Set by the issuer with `setProxies`,
  within `may_proxy`.

Each proxied call has three outcomes, chosen by the handler: it **aborts** (the action is
refused with the issuer's words); it answers **continue** (the built-in rule then runs for
the original sender, as if nobody had been asked); or it answers **handled** (the built-in
does not run).

The issuer's service reaches the built-in rule through the **base actions**, which only the
issuer may call and only while the group is proxied: `baseTransfer`, `baseSetOrder`,
`baseSetOffer`, `baseGetEscrow`. It reports movements in its own books with `issuerEvent`.

What a caller must know:

- **`getToken` is never proxied.** Read `proxies` and `may_proxy` there before trusting a
  token.
- **A token with any bit in `may_proxy` promises only its interface.** The sums, the terms,
  freeze and take rules hold only for what Tokens itself accounts for. Such a token must
  keep the issuer's rights to take, freeze and cancel, and must be "issuer sees all".
- A token with `may_proxy` 0 (every plain `create`) can never be proxied, whatever its
  issuer's service becomes.
- With bit 2 (accept) in `may_proxy` the issuer has a **say over who holds the token**:
  `allowHolder` records an approval in advance and `denyHolder` a rejection; `forgetHolder`
  takes the record away. Without the bit the token is "open to all".

Source: `core/src/lib.rs:240`, `core/src/actions.rs:442` (`gate`),
`rust/psibase/src/services/tokens.rs:730`; tests `core/src/proxies.rs:226`,
`core/src/proxies.rs:994`, `service/src/issuer_tests.rs:1103`

### 2.20 Cancelling an issuance

The issuer of a token that is not uncancellable can `cancel(token_id, days)` it, for good.
From that block every action of the token is refused for everybody, the issuer included, with
"this token is cancelled". Holders lose what they held. What is stored is then removed with
`sweep`: by the issuer at once, by anyone once `days` (0 to 30) have passed. Reads
(`getToken`, `getBalance`, `getEscrow`) still answer.

Source: `core/src/actions.rs:1843`, `core/src/actions.rs:1877`; tests
`core/src/cancel.rs:164`, `core/src/cancel.rs:410`, `core/src/cancel.rs:507`

### 2.21 Three different things called "standing"

| Term | Where it lives | What it is |
|---|---|---|
| Standing **order** | `orders` bits 1, 2 of a row | "Prove every transfer out of here" |
| Standing **offer** | `OfferTable` | "Open escrows of this kind with me, on these terms" |
| Standing **permission** | The user's browser | "This app may take up to X without asking" |

A **standing permission** is not on chain at all. It is kept by the wallet's client plugin
in the user's browser: the user allows one app to take payments in one token up to a limit
per payment and a limit per number of days, to the app's own account. The chain sees only
ordinary transfers signed by the user. See the client plugin reference (`allow`, `pay`,
`my_permission`, `revoke`).

### 2.22 Sub-accounts

Two unrelated things carry this name.

**Sub-accounts of the chain.** An account `name` may create accounts `name+1`, `name+2`, ...
(the low byte of the account number is the index). Only the account itself creates them.
Tokens uses this in two places:

- The query service is the sub-account `tokens+1`. It alone may call `readAs`.
- **A trustee's own sub-account reads as the trustee.** `getEscrow` and `getBalance` answer
  the sub-account of an address's trustee as they would answer the trustee. This lets a
  service's query service (`escrow+1`) read what the service (`escrow`) keeps. A
  beneficiary's sub-account is not answered.

**Sub-accounts in the wallet.** The client plugin calls an address that an account keeps for
itself under a kind and a tag (`{alice, alice, kind, tag}`) a sub-account, and lets the user
name it. On chain it is an ordinary escrow whose trustee and beneficiary are the same
account. See `create_sub_account`, `sub_deposit`, `sub_withdraw`, `sub_move` in the client
plugin reference.

Source: `core/src/lib.rs:36` (`parent`), `core/src/actions.rs:1795`; tests
`core/src/proxies.rs:1854`, `service/src/issuer_tests.rs:1762`

### 2.23 Events, in one paragraph

Every change the service makes is reported by an event that names its readers: everybody
("public"), or a list of accounts. Every event is a **UI event**: it is streamed to the open
connections of those readers and stored nowhere; a page that has a query's answer applies
them, in order, and then shows what the query would answer now. The service emits no
history event. What is kept of a movement, and of a change to a token, is its entry in the
[history log](#the-history-log), a row of the service that queries read. A transfer may
also emit the public **merkle event** `proven`. An event carries the amount moved, never a
balance; a `Transferred` carries the transfer's number. See
[Events](#42-ui-events-of-the-service-signals).

### 2.24 Token statistics

Each token's record keeps public lifetime totals: how many movements changed the funds'
beneficiary ("transfers") and their volume; how many kept the beneficiary and changed the
trustee ("custody moves") and their volume; and how many accounts have an own balance above
zero ("holders"). Once per day on which the token moved, the totals as they stood at the
close of the previous active day are written to one row of `DayTable` (and told in the UI
event `DayClosed`). The rows are kept 18 months, as the log is. A transfer that waits is
counted once, when it is sent; its claim is not counted.

Source: `core/src/stats.rs:16`, `core/src/stats.rs:61`, `core/src/actions.rs:630`; test
`core/src/tests.rs:1374`

## 3. Tutorial

Worked examples, in order. Each gives the exact calls, what the chain then holds, and which
events a signed-in page receives. Calls are written
`account: tokens.action(argument: value, ...)`, meaning the transaction's sender is
`account`. An address is written `{trustee, beneficiary, kind}` or
`{trustee, beneficiary, kind, tag}`; in the action itself it is a record with those four
members, the tag a 64-bit number (0 for none; in JSON its decimal digits in a string).

The examples use a token with precision 4, so the amount 15000 is shown as `1.5000`.

Every example was checked against the rule in `core/src/actions.rs` and against a test,
named at the end of each section.

### 3.1 Create a token

```
alice: tokens.create(precision: 4, max_issued: 10000000000)      -> 7
```

`precision: 4` means four decimal places; `max_issued` is `1,000,000.0000`, the most that
can ever be minted. The answer is the new token's number, here 7.

The chain now holds:

| Where | What |
|---|---|
| Token record 7 | issuer `alice`, precision 4, settings 0, `proxies` 0, `may_proxy` 0 |
| Totals of 7 | issued 0, retired 0 |
| `{alice, alice, 0}` | amount 0: alice's balance is open (creating is accepting) |

Events:

| Event | Readers | Fields |
|---|---|---|
| `TokenCreated` | Everybody | token 7, precision 4, max_issued, issuer alice, flags 0 |
| `Accepted` | alice | token 7, account alice, issuer alice |

Because the token was made with plain `create`: alice may take from and freeze any address
of it and may cancel it; anyone may accept it; it can never be proxied; alice reads only the
addresses she is a party of.

To give the token a name at once, or settings, or the right to proxy:

```
alice: tokens.createNamed(precision: 4, max_issued: 10000000000,
                          settings: 0, may_proxy: 0, name: "gold")   -> 7
```

The token is then called `alice.gold`, and one more public event, `NameSet`, follows. The
name is written here as its text, which is how JSON carries a `TokenName`; in a packed
action it is the 64-bit code of that text (`TokenName::from_exact("gold")`). The service
does not check the number against the coder: the sender makes it from text.

To give up rights later, one at a time and for good:

```
alice: tokens.setTokenConf(token_id: 7, setting: 1)   // unrecallable
alice: tokens.setTokenConf(token_id: 7, setting: 2)   // unfreezable
alice: tokens.setTokenConf(token_id: 7, setting: 4)   // uncancellable
```

Each emits the public `TokenFlagsSet` with the whole settings byte (1, then 3, then 7). The
argument is the bit's value, so all three at once is `setting: 7`, with one event.

Checked against: `core/src/actions.rs:700`, `core/src/actions.rs:1593`; tests
`core/src/tests.rs:263`, `service/src/tests.rs:4511`, `service/src/tests.rs:3797` (names)

### 3.2 Issue

**Mint to the issuer's own balance:**

```
alice: tokens.mint(token_id: 7, amount: 10000000, memo: "first issue")
```

This is the transfer rule from `{alice, alice, 2}` (unissued) to `{alice, alice, 0}`.

| Where | Before | After |
|---|---|---|
| Totals of 7: issued | 0 | 10000000 |
| `{alice, alice, 0}` | 0 | 10000000 (`1,000.0000`) |

Events:

| Event | Readers | Fields |
|---|---|---|
| `Transferred` | alice | from `{alice, alice, 2}`, to `{alice, alice, 0}`, amount 10000000, flags 0, memo "first issue", by alice |
| `Supply` | Everybody | token 7, issued 10000000, retired 0 |

**Issue straight to another account.** There is no "mint to" action; the issuer names the
unissued address as `from` of an ordinary transfer:

```
alice: tokens.transfer(token_id: 7,
                       from: {alice, alice, 2}, to: {bob, bob, 0},
                       amount: 500000, memo: "welcome", data: [], flags: 0, terms: 0)
```

What happens on arriving is decided by bob, as for any transfer (next section). If bob has
not accepted token 7, the funds wait at `{alice, bob, 1, <tag>}`, and `issued` has gone up
all the same.

Refusals to expect: anyone but the issuer, "only the token's owner may do this"; more than
is left to issue, "max issued supply exceeded".

Checked against: `core/src/actions.rs:284`, `core/src/actions.rs:807`; test
`core/src/rules.rs:2912`

### 3.3 Send, accept, and refuse

Bob has never seen token 7. Alice pays him `3.0000`:

```
alice: tokens.transfer(token_id: 7,
                       from: {alice, alice, 0}, to: {bob, bob, 0},
                       amount: 30000, memo: "for the bread", data: [], flags: 0, terms: 0)
```

Bob has no balance row, so the payment **waits**. The service makes a tag (call it `T1`) and
puts the funds in a temporary escrow that alice keeps for bob:

| Where | Holds |
|---|---|
| `{alice, alice, 0}` | 30000 less |
| `{alice, bob, 1, T1}` | 30000, terms 67 (either may take it, whole only) |
| `{bob, bob, 0}` | no row |

Event, to alice and to bob:

| Event | Fields |
|---|---|
| `Transferred` | from `{alice, alice, 0}`, **to `{alice, bob, 1, T1}`**, to_terms 67, amount 30000, memo "for the bread", by alice |

Bob's page learns `T1` from that event's `to`, or later from the query `mine` (the row has
kind 1). Before asking, alice could have learned what would happen:

```
anyone: tokens.canReceive(token_id: 7, from: {alice, alice, 0}, to: {bob, bob, 0})   -> 2
```

(0 it would fail, 1 it would land, 2 it would wait.)

**Bob accepts.** Two actions, normally in one transaction: accepting the token, then taking
the payment.

```
bob: tokens.accept(token_id: 7)
bob: tokens.transfer(token_id: 7,
                     from: {alice, bob, 1, T1}, to: {bob, bob, 0},
                     amount: 30000, memo: "thank you", data: [], flags: 0, terms: 0)
```

| Where | Holds |
|---|---|
| `{alice, bob, 1, T1}` | removed |
| `{bob, bob, 0}` | 30000 |

Events:

| Event | Readers | Fields |
|---|---|---|
| `Accepted` | bob | token 7, account bob, issuer 0 |
| `Transferred` | alice, bob | **from `{alice, bob, 1, T1}`**, from_terms 67, to `{bob, bob, 0}`, memo "thank you", by bob |

The claim without the `accept` first is refused: "the account has not accepted this token".
A claim of part of the amount is refused: "these funds leave only in full".

**Or bob refuses.** He sends the whole escrow back; he does not need to have accepted the
token for that:

```
bob: tokens.transfer(token_id: 7,
                     from: {alice, bob, 1, T1}, to: {alice, alice, 0},
                     amount: 30000, memo: "not mine", data: [], flags: 0, terms: 0)
```

The funds land in alice's balance (funds going back to the account that kept them always
land). **Or alice cancels**: the same transfer, sent by alice, at any time before bob takes
it.

**Letting later payments land.** Accepting the token does not make deposits land. Bob says
so separately:

```
bob: tokens.setState(token_id: 7, state: 1)        // 0 ask, 1 accept, 2 reject
```

Event `StateSet` (to bob alone). From now on a transfer to `{bob, bob, 0}` lands at once and
is one event. With `state: 2` it is refused: "the receiver rejects this token".

Checked against: `core/src/actions.rs:933`; tests `core/src/rules.rs:709`,
`core/src/rules.rs:2541`, `service/src/tests.rs:839`, `service/src/tests.rs:1076`

### 3.4 A transfer that waits and settles

Bob now accepts token 7 and lets deposits land. Alice wants bob to acknowledge one payment
anyway (an invoice she wants confirmed). She sets the wait flag:

```
alice: tokens.transfer(token_id: 7,
                       from: {alice, alice, 0}, to: {bob, bob, 0},
                       amount: 250000, memo: "invoice 88", data: [], flags: 2, terms: 0)
```

`flags: 2` is `WAIT`. The funds go to `{alice, bob, 1, T2}` although bob's setting is
"accept". They settle exactly as in 3.3: bob transfers the whole escrow to his balance, or
back to alice; or alice takes it back.

**With a receipt.** Alice wants a merkle event (a proof for a third party) of her payment
and of bob's acceptance. `flags: 3` (`PROVE` + `WAIT`) proves her own transfer. The
acceptance is bob's transfer out of the escrow; it is proven if the escrow carries alice's
standing order. So alice sends two transactions, the second before bob takes the payment:

```
transaction 1
alice: tokens.transfer(token_id: 7, from: {alice, alice, 0}, to: {bob, bob, 0},
                       amount: 250000, memo: "invoice 88", data: [], flags: 3, terms: 0)

transaction 2, once T2 is known
alice: tokens.setOrder(token_id: 7, address: {alice, bob, 1, T2}, on: true, terms: none)
```

`on: true` sets alice's own order bit on that row; `terms: none` because the row exists.
The two cannot be one signed transaction: `T2` is the transfer's number, which the chain
gives when the transfer runs, so it does not exist until then. Alice reads `T2` from the
first transaction's `Transferred` event (its `seq`, which is also the tag of its `to`), or
from the query `heldByMe`. If bob takes the escrow before the second transaction, his transfer is
not proven. When bob takes it afterwards, his transfer emits `proven` too, without bob
asking.

Remember that a merkle event is public: token, both addresses, amount, memo and data can be
read by anyone who names the two accounts.

Events of the second action: `OrdersSet` (to alice and bob) with the escrow's address, terms
67 and orders 1.

Checked against: `core/src/actions.rs:1200`, `core/src/actions.rs:1425`; tests
`core/src/rules.rs:2624`, `core/src/rules.rs:2269`, `service/src/tests.rs:3041`

### 3.5 An escrow between buyer, seller and agent

Alice (the buyer) buys from bob (the seller). Neither trusts the other; both trust `agent`.
The agent keeps alice's payment for bob until alice confirms, and can send it back.

The pieces, from the Escrow concept: an **address** `{agent, bob, 16, D}` (the agent keeps it, for
bob, under the agent's kind 16, with the deal's tag `D`), and **terms** 5: the trustee may
withdraw (1) and others may pay in (4). The beneficiary may not withdraw: bob cannot take
the money before the agent releases it.

**Once, the agent sets up.** It accepts the token (a trustee must) and publishes its offer:

```
agent: tokens.accept(token_id: 7)
agent: tokens.setOffer(token_id: 7, kind: 16, terms: 5)
```

Event `OfferSet` (public): trustee agent, token 7, kind 16, terms 5. Anyone can read the
offer: `tokens.getOffer(token_id: 7, account: agent, kind: 16) -> 5`.

**Alice pays in.** The agent's app gives the deal a tag, say
`D = 000000000000000000000000000004d2`. Alice states the terms she was shown:

```
alice: tokens.transfer(token_id: 7,
                       from: {alice, alice, 0}, to: {agent, bob, 16, D},
                       amount: 1000000, memo: "order 1234", data: [], flags: 0, terms: 5)
```

The row does not exist; the agent offers kind 16; so the row opens under the offer with
terms 5, and alice's stated 5 matches. Had the agent changed its offer in the meantime, the
transfer would be refused: "the address's terms are not the terms the depositor expects".

| Where | Holds |
|---|---|
| `{alice, alice, 0}` | 1000000 less |
| `{agent, bob, 16, D}` | 1000000, terms 5, orders 0 |

Event `Transferred`, to alice, agent and bob: to `{agent, bob, 16, D}`, to_terms 5, amount
1000000, memo "order 1234", by alice. Bob did not need to have accepted token 7 for this: he
is a beneficiary who cannot withdraw.

**Bob checks before shipping.** He is the beneficiary, so he is answered:

```
bob: tokens.getEscrow(token_id: 7, address: {agent, bob, 16, D})
     -> { amount: 1000000, terms: 5, orders: 0, exists: true }
```

**Release.** Alice tells the agent (off chain, or through the agent's own app) that the
goods arrived. The agent pays bob:

```
agent: tokens.transfer(token_id: 7,
                       from: {agent, bob, 16, D}, to: {bob, bob, 0},
                       amount: 1000000, memo: "released, order 1234", data: [],
                       flags: 0, terms: 0)
```

What bob set decides the arrival. If bob accepts token 7 and lets deposits land, the funds
are in his balance. Otherwise they wait at `{agent, bob, 1, T3}`, and bob takes them as in
3.3 (`accept`, then the claiming transfer). The escrow row, now empty, is removed (its terms
do not keep it at zero).

Events: `Transferred` to agent and bob (from the escrow, from_terms 5); and bob's claim, if
there is one.

**Refund.** Instead, the agent sends the money back:

```
agent: tokens.transfer(token_id: 7,
                       from: {agent, bob, 16, D}, to: {alice, alice, 0},
                       amount: 1000000, memo: "refund, order 1234", data: [],
                       flags: 0, terms: 0)
```

It lands or waits by alice's own setting. A split is two transfers of two amounts: the
terms do not have "all or nothing", so any part may leave.

**What each party relies on.**

- Bob cannot take the funds (terms without bit 2). Alice cannot take them back (she is no
  party of the address). Only the agent moves them, to wherever it decides: that is the
  trust placed in the agent.
- The terms cannot change after the row opened.
- The token's issuer can still take or freeze the escrow unless the token is unrecallable
  and unfreezable. Check `getToken(7).flags` before relying on an escrow in a token.

**An escrow contract instead of a trusted person.** When the agent is a service, its code is
what limits it. The `Escrow` demo package (`packages/user/Escrow/DESIGN.md`) is built from
exactly these pieces and three addresses per deal:

| Address | Terms | Who withdraws |
|---|---|---|
| FUNDING `{buyer, escrow, 16, seed}` | 3 | The buyer, and `escrow` once, to pull the funds |
| HELD `{escrow, seller, 16, id}` | 1 | `escrow` only |
| RELEASED `{escrow, party, 17, id}` | 3 | The party (seller or buyer) |

The buyer's transfer into FUNDING and the call that opens the deal are one transaction. The
service opens HELD by its own transfer that states terms 1, then reads the row back with
`getEscrow` and aborts unless it holds what it expects. A release is its transfer from HELD
to the seller's RELEASED row, which the seller collects when it likes; a refund is the same
to the buyer's RELEASED row.

Checked against: `core/src/actions.rs:933` (opening under an offer, stated terms),
`core/src/actions.rs:1350`; tests `core/src/rules.rs:1259`, `core/src/rules.rs:2099`,
`service/src/issuer_tests.rs:2051`, `packages/user/Escrow/DESIGN.md`

### 3.6 Reading balances and history by query, with paging

The examples are query text. Posted to `https://tokens.<network>/graphql` with the
session of the account, they are answered as JSON: `{"data": {...}}`, with `"errors"`
beside it where a field refused. The values shown are examples; the shapes are those the
tests cited read.

**1. An account's balances.** Ask for both lists of the wallet in one query, so that they
are read at one block. Each row can carry its token's details.

```graphql
query {
  mine(user: "bob", first: 2) {
    edges { cursor node { tokenId trustee beneficiary kind kindName tag amount terms orders
                          token { precision name label } } }
    pageInfo { hasNextPage endCursor }
  }
  heldByMe(user: "bob", first: 2) {
    edges { cursor node { tokenId beneficiary kind tag amount } }
    pageInfo { hasNextPage }
  }
  headBlock
}
```

```json
{ "data": {
    "mine": {
      "edges": [
        { "cursor": "2/bob/0/0",
          "node": { "tokenId": 2, "trustee": "bob", "beneficiary": "bob", "kind": 0,
                    "kindName": "none", "tag": "0", "amount": "11", "terms": 7, "orders": 0,
                    "token": { "precision": 4, "name": null, "label": "alice.#2" } } },
        { "cursor": "3/alice/1/7719839514218201088",
          "node": { "tokenId": 3, "trustee": "alice", "beneficiary": "bob", "kind": 1,
                    "kindName": "waiting", "tag": "7719839514218201088", "amount": "12",
                    "terms": 67, "orders": 0,
                    "token": { "precision": 4, "name": null, "label": "alice.#3" } } }
      ],
      "pageInfo": { "hasNextPage": true, "endCursor": "3/alice/1/7719839514218201088" } },
    "heldByMe": { "edges": [], "pageInfo": { "hasNextPage": false } },
    "headBlock": 12 } }
```

(A tag is a 64-bit number, written in text as its decimal digits in a string, `"0"` for
none; the tag shown is an example: a waiting transfer's tag is the number of the transfer
that sent it. A cursor of this list is `token/trustee/kind/tag`.) The first row is bob's own balance: trustee
and beneficiary are both bob, kind 0, no tag; `terms` 7 is "both may withdraw" plus
"deposits land". The amount `"11"` of a token with precision 4 is shown as 0.0011. The
second row is a transfer from alice that waits for bob: kind 1, held by alice, `terms`
67. `hasNextPage` is true, so there is more. To read on, give `endCursor` as `after`:

```graphql
query { mine(user: "bob", first: 2, after: "3/alice/1/7719839514218201088") {
  edges { cursor node { tokenId trustee kind amount } }
  pageInfo { hasPreviousPage hasNextPage endCursor } } }
```

The answer is the next two rows. Its `hasPreviousPage` is true because a cursor was
given. Checked against
`an_accounts_two_lists_are_read_a_page_at_a_time_in_the_order_of_their_keys`
(`packages/user/Tokens/service/src/tests.rs:1503`; the pages at lines 1652 to 1668, the
cursor's form at 1678).

**2. One address.** What alice holds for bob in token 3 under her kind 16:

```graphql
query { address(tokenId: 3, trustee: "alice", beneficiary: "bob", kind: 16, tag: "0") {
  amount terms orders } }
```

```json
{ "data": { "address": { "amount": "5", "terms": 3, "orders": 0 } } }
```

Bob and alice are answered. Anybody else gets `"address": null` and an error whose
message starts "permission denied". An address where nothing is stored is
`"address": null` with no error (`tests.rs:1744` to `tests.rs:1769`). The value of `terms`
here is an example: it is whatever terms the escrow was opened with.

**3. History, a page at a time.** History is the service's log, read from the newest
back. Ask for the newest two entries:

```graphql
query {
  history(user: "bob", last: 2) {
    edges { cursor node { seq transfer { time tokenId from to amount flags memo data by } } }
    pageInfo { hasPreviousPage endCursor }
  }
}
```

```json
{ "data": {
    "history": {
      "edges": [
        { "cursor": "7719839514218201089",
          "node": { "seq": "7719839514218201089",
                    "transfer": { "time": "2026-12-16T10:00:03Z", "tokenId": 3,
                      "from": { "trustee": "alice", "beneficiary": "alice", "kind": 0, "tag": "0" },
                      "to": { "trustee": "alice", "beneficiary": "bob", "kind": 1,
                              "tag": "7719839514218201089" },
                      "amount": "40", "flags": 0, "memo": "second", "data": [],
                      "by": "alice" } } },
        { "cursor": "7719839514218201088",
          "node": { "seq": "7719839514218201088",
                    "transfer": { "time": "2026-12-16T10:00:03Z", "tokenId": 3,
                      "from": { "trustee": "alice", "beneficiary": "alice", "kind": 0, "tag": "0" },
                      "to": { "trustee": "alice", "beneficiary": "bob", "kind": 1,
                              "tag": "7719839514218201088" },
                      "amount": "30", "flags": 0, "memo": "first", "data": [],
                      "by": "alice" } } }
      ],
      "pageInfo": { "hasPreviousPage": true, "endCursor": "7719839514218201088" } } } }
```

The edges are in the order read: newest first on a page asked with `last`. A cursor is the
entry's number (`Seq`), which is also `seq`. Each of these two entries is a payment from
alice to bob that waits: the funds left alice's own balance (`from`) and are now held by
alice for bob (`to`, kind 1), at the address whose tag is the transfer's own number. The
two were made in one block: their numbers differ by one. `hasPreviousPage` is true, so
there are older entries. To read the page before, give `endCursor` as `before`:

```graphql
query { history(user: "bob", last: 2, before: "7719839514218201088") {
  edges { cursor node { seq transfer { amount memo } } }
  pageInfo { hasPreviousPage endCursor } } }
```

Repeat while `hasPreviousPage` is true. Do not use `hasNextPage` of a page asked with
`last`: it is always `false`. An entry that is no movement of funds (a change to a token
the account issues, a swept row) has `transfer` null and `change` or `swept` instead; ask
for those members to see them. Checked against the chain tests of
`packages/user/Tokens/service/src/history_tests.rs`
(`history_of_one_token_is_only_that_token_and_pages_by_number_newest_first`,
`every_party_of_a_move_between_two_escrows_finds_it_in_its_history_in_order`).

`history` takes no filter. To show only the movements of bob's own balance in token 3,
read `history(user: "bob", tokenId: 3, ...)` and keep the entries whose `from` or `to` is
`{bob, bob, 0, 0}`: the page may then show fewer rows than it has; go on from `endCursor`
while `hasPreviousPage` is true. The wallet's Details view of a row and its Activity view
do exactly this.

**4. One transfer by its number.** A transfer action returns its number. Its entry, with
the memo and the data, is read back by it:

```graphql
query { transfer(user: "bob", seq: "7719839514218201088") { seq time amount memo by from to } }
```

Only a party of the transfer (an account of one of its two addresses) is answered, and the
issuer of a token that lets its issuer see all. Anybody else is refused, not answered null.


### 3.7 Calling from another service

A service calls Tokens through its declaration, `psibase::services::tokens` in Rust
(`rust/psibase/src/services/tokens.rs`) or `include/services/user/Tokens.hpp` in C++. The
sender of each call is the calling service's own account, so the service acts on addresses
it is a party of.

```rust
use psibase::services::tokens::{Address, Kind, Terms, TransferFlags, Wrapper as Tokens};

// Before touching a token: what does its issuer route to its own service?
let token = Tokens::call().getToken(token_id).expect("no such token");
assert!(token.cancelled == 0 && token.may_proxy.is_empty());

// To open escrows as their trustee the service must have accepted the token.
// Accepting twice does nothing.
Tokens::call().accept(token_id);

// Move what this service keeps for `user` (its kind 16) to the user's own balance.
Tokens::call().transfer(
    token_id,
    Address::held(psibase::get_service(), user, Kind::FIRST_FREE),
    Address::own(user),
    amount.into(),                                  // smallest units
    psibase::Memo::new("withdrawal".to_string()).unwrap(),
    vec![],                                         // data
    TransferFlags::NONE,                            // flags
    Terms::NONE,                                    // terms: nothing stated
);

// Read back, in the same transaction, what is at an address this service is a party of.
let row = Tokens::call().getEscrow(
    token_id,
    Address::held(psibase::get_service(), user, Kind::FIRST_FREE),
);
// row.amount.value, row.terms (a Terms), row.orders (an Orders), row.exists

// What to call the token where it is shown: "psi", "mybank.usd-savings", "alice.#7".
let label = psibase::services::tokens::label_of(token_id, token.issuer);
```

The bytes of the interface are named types (`Kind`, `TransferFlags`, `Terms`, `Orders`,
`TokenSettings`, `Proxies`): a service declares its own kind as `Kind::own(n)` (16 + n) and
combines bits with `|` (`Terms::TRUSTEE_WITHDRAWS | Terms::KEEP_ZERO`).

Points to keep in mind:

- **Pulling a user's funds.** A service cannot take from a user's own balance. The pattern is
  the one of the Escrow demo: the user transfers into `{user, service, kind, tag}` (the
  user's own namespace, default terms 3), and the service, as beneficiary, transfers it on.
  Both actions are in one transaction that the user signs.
- **Paying a user.** A transfer to a user's own balance may wait under the service
  (`{service, user, 1, tag}`), or be refused if the user rejects the token. Ask
  `canReceive` first, or pay into an escrow under the service's own offer, which never
  waits.
- **A failed call aborts the transaction** with the words listed under [Errors](#6-errors).
- **Reads.** `getToken`, `getOffer`, `getName`, `getNamed` and `canReceive` are public.
  `getBalance` and `getEscrow` answer only a party of the address (and the trustee's own
  sub-accounts, and an issuer that sees all).
- **An issuer's service** that wants its token's actions routed to it implements the handlers
  of `psibase::services::tokens::issuer` and must check in each that its caller is the
  account `tokens`: anybody can call an action.

Checked against: `packages/user/Escrow/service/src/chain.rs:218`,
`rust/psibase/src/services/tokens.rs:55` (`Address`), `:81` (`held`), `:248` (`label_of`),
`service/src/tests.rs:839`

### 3.8 Calling the client plugin, and a UI that stays current from its events

Both examples use the names of the tests they are checked against: alice is signed in, token 1 is
psi with 4 places.

**Example 1: a view sends a payment, and accepts one that waits.**

Alice's view sends bob 5 psi:

```
send(token: 1, to: "bob", amount: "5", memo: "lunch", require_ack: false)
```

What the view then receives, in order:

1. The event `request_changed` with a `Request` whose `status` is `asked` and whose `what` is
   "send 5 psi to bob".
2. Nothing while the host signs and sends one transaction with one action, `transfer`.
3. The event `request_changed` with `status` `confirmed` and the transaction's id.
4. The reply to `send`: a `Receipt` with `request` 1, the 64 hex digits of the transaction's id,
   and the text "Sent 5.0000 psi to @bob: applied in block <n>" (or ": applied" where the host
   named no block).
5. When the events of that block arrive: `history_changed`, `balance_changed` (alice's line with
   the new amount), `escrow_changed` if the payment waits for bob, then `synced`.

If the chain refuses the transaction, step 3 carries `status` `failed` with the service's
sentence, and step 4 is a failure of the kind `chain` with that sentence. If no word comes back,
the failure has the kind `unknown-outcome` and the text "Sent 5.0000 psi to @bob; it is not known
whether it was applied. Look at the token's activity before sending it again."

(Steps 1 to 4: `packages/user/Tokens/client-plugin/tests/wallet.rs`, test
`a_command_is_a_request_one_transaction_and_its_outcome`,
`packages/user/Tokens/client-plugin/tests/wallet.rs:321`. Step 5: test
`events_change_the_tables_and_say_so`, `packages/user/Tokens/client-plugin/tests/wallet.rs:189`.
The failures: test
`an_outcome_that_is_not_applied_never_reaches_a_receipt_and_is_never_said_to_be_applied`,
`packages/user/Tokens/client-plugin/tests/wallet.rs:3715`. The receipt's words:
`packages/user/Tokens/client-plugin/src/show.rs:718`.)

Now bob sends alice 0.0250 of token 7, which alice has never accepted. The payment waits at `{bob,
alice, 1, tag}`. Alice's view receives `notice` ("bob sent you ...: for you"), then a step with
`history_changed`, `token_changed` (token 7 is new to the wallet), `balance_changed` (a line for
token 7 with `accepted` false), `escrow_changed(7)` and `synced` (the order is that of
`packages/user/Tokens/client-plugin/src/state.rs:742`). The view reads the waiting transfer:

```
waiting(page: {first: 10})
  -> one edge: {token_id: 7, creditor: "bob", debitor: "alice",
                amount: "0.0250", memo: "for you", tag: 9034176153772163021,
                incoming: true, ...}
```

and accepts it, passing the tag back as it is (a 64-bit number, never 0; the one shown is an
example):

```
accept(token: 7, creditor: "bob", tag: 9034176153772163021, memo: "thanks")
```

The plugin asks the node whether alice has accepted token 7. She has not, so the one transaction
has two actions: `accept` (alice accepts the token) and then `transfer` (the claim). Neither is
applied without the other. For a second payment of the same token the transaction has `transfer`
alone. The view receives `request_changed` twice and the receipt "Accepted 0.0250 <token> from
@bob: applied ...", and then, with the block's events, `history_changed`, `balance_changed` (the
line now has the amount and `accepted` true), `escrow_changed(7)` and `synced`.

(`packages/user/Tokens/client-plugin/tests/wallet.rs`, test
`the_first_payment_of_a_token_is_claimed_with_the_tokens_acceptance_in_one_transaction`,
`packages/user/Tokens/client-plugin/tests/wallet.rs:1101`: the two actions, then one. The
receipt's words: `packages/user/Tokens/client-plugin/src/plugin.rs:1318`. The test does not assert
the events of the two blocks; their order is read from
`packages/user/Tokens/client-plugin/src/state.rs:742`.)

**Example 2: a UI that stays current from the plugin's events.**

The view reads once and then reads again only what an event names. It never computes a balance and
never polls.

At start:

```
summary()                      // who, block, status, counts
home()                         // the first screen's words
figures(fuel: none, page: {first: 50})   // the list of tokens
waiting_rows(page: {first: 50}, from_now_on: false)
```

Then, on each event:

| Event | Read again |
|---|---|
| `synced(block)` | `summary`, `home` |
| `stale(reason)`, `answered(block, reason)` | `summary`, `home` (they say it is not live) |
| `balance_changed(line)` | the token list; `accounts`; that token's `groups` if shown |
| `many_balances_changed()` | the token list; `accounts`; the `groups` of the token that is shown |
| `escrow_changed(token)` | `waiting_rows`; the token list; `accounts`; that token's `groups` if shown |
| `many_escrows_changed()` | `waiting_rows`; the token list; `accounts`; the `groups` of the token that is shown |
| `token_changed(token)` | nothing: replace the details held |
| `many_tokens_changed()` | the token list; `token` for the token that is shown |
| `history_changed(since, moves)` | the page of `activity` that is shown |
| `request_changed(request)` | nothing: update the row of that command |
| `issued_changed()` | `issued_tokens` |
| `permission_changed(app, token)` | `permissions`, `payment_permissions` |
| `decisions_changed()` | `decisions` |
| `liveness_changed(liveness)` | nothing: show the line it carries |
| `notice(text)` | nothing |

Three rules follow from the code. First, a view waits for `synced` before it treats a step as
complete: `synced` is the last event of a step about its block (only `liveness_changed` can
follow it in the step, where the step changed the liveness's state). Second, `groups` is read
from the node and is not kept current, so the view asks it again on `balance_changed` or
`escrow_changed` for that token, on `many_balances_changed` or `many_escrows_changed` for the
token that is shown, and after its own commands. Third, a page read past the first hundred rows
of a list is not kept current either; the view reads it again on `history_changed`,
`escrow_changed` or `many_escrows_changed`.

A fourth rule is the plugin's own: one step says at most 64 single events of a kind
(`events::MAX_OF_A_KIND`). Where more balances than that changed or went in one step, the step
says `many_balances_changed()` once and no `balance_changed`; in the same way
`many_tokens_changed()` stands for more than 64 `token_changed`, and `many_escrows_changed()` for
the escrows of more than 64 tokens. Each kind is counted for itself. These three name no row, so a
view cannot apply them: it reads again, with the calls it read with at its start. A view that
keeps rows from `balance_changed` or `token_changed` and passes these three by goes on showing
old figures, and nothing tells it so.

(The terminal view does exactly this: `packages/user/Tokens/cli-view/src/lib.rs`, `impl
EventsHandler for View`. The events of a step and their order:
`packages/user/Tokens/client-plugin/src/state.rs:742`. The first answer sends `token_changed`
for each token and `balance_changed` for each line, then `synced`: test
`a_read_before_the_first_answer_waits_for_it`,
`packages/user/Tokens/client-plugin/tests/wallet.rs:160`. That is so up to 64 of each;
the first answer of a wallet of more tokens or lines sends `many_tokens_changed` or
`many_balances_changed` in their place: test
`the_first_answer_says_each_token_and_each_balance_up_to_the_most_of_a_kind_and_one_event_a_kind_past_it`,
`packages/user/Tokens/client-plugin/tests/wallet.rs:6903`. A block with nothing for the
user sends only `synced`: test `events_change_the_tables_and_say_so`,
`packages/user/Tokens/client-plugin/tests/wallet.rs:189`.)


## 4. Reference: public

What may be relied on.

### 4.1 Actions

The actions of the service `tokens`. In every action:

- `token_id` is the token's number. A number that is no token gives "token not found". A
  cancelled token gives "this token is cancelled" in every action except the reads and
  `sweep`.
- **The bytes of the interface have named types**: `Kind` (an address's type),
  `TransferFlags`, `Terms`, `Orders`, `TokenSettings`, `Proxies`. Each is one byte on the
  chain and a number in JSON; the signatures below name the type, and
  [Types of the service](#46-types-of-the-service) lists each type's values and bits. A
  token's name is a `TokenName` (8 bytes; its text in JSON), an icon a `PackageHandle` (36
  bytes).
- An **amount** (`Quantity`) is a whole number of the token's smallest unit.
- An **address** (`Address`) that is not well formed gives "not an address"
  (see [Address](#24-address)).
- A refusal aborts the whole transaction with the words quoted; nothing the action did is
  kept. The words are exact.
- "Emits" lists UI events by their name in `core/src/events.rs`. No event is stored. Events
  are emitted only where something changed, unless said otherwise.
- **The history log.** Besides its events, an action writes one entry of the
  [history log](#the-history-log), under a number of its own (`Seq`), for each movement of
  funds (a transfer, a mint, a burn, a base transfer, an issuer's own account of a
  movement), for each row a sweep removes that held funds, and for each change to a token
  (created, a setting turned on, what it proxies, cancelled, named, icon set, icon removed,
  the issuer's history turned on or off, the record removed). Nothing else is logged:
  acceptance, the arrival setting, orders, offers, a freeze and the issuer's records of
  holders are current state plus a UI event. The entry's rows are paid by the transaction
  (see [What a row costs](#28-what-a-row-costs-in-bytes)), and each new entry removes up to
  two entries older than 18 months.
- "Proxied" means: where the token routes that group of actions to its issuer's service
  (see [Issuer overrides](#219-issuer-overrides-proxied-tokens)), the issuer's handler is
  asked first and may refuse with its own words, let the built-in rule run, or do the work
  itself (then nothing below happens in this service).

Summary:

| Action | Who may call | In one line |
|---|---|---|
| `init` | Anyone | Set the service up, once |
| `create`, `createWith`, `createNamed` | Anyone | Make a token; the sender is its issuer |
| `transfer` | A party of `from`; the issuer | Move funds between two addresses |
| `mint` | The issuer | Issue to the issuer's own balance |
| `burn` | A holder | Destroy from the sender's own balance |
| `accept` | Any account, for itself | Agree to the token; open the balance |
| `setState` | An account that accepted | What happens to others' deposits |
| `setOffer` | An account that accepted | Offer escrows of a kind on terms |
| `setOrder` | A party of the address | Standing order; set an escrow up, with an order or empty with none |
| `freeze` | The issuer | Freeze or unfreeze an address |
| `allowHolder`, `denyHolder`, `forgetHolder` | The issuer | Approve or reject an account in advance; take the record away |
| `setTokenConf` | The issuer | Give rights up, for good |
| `setHistory` | The issuer | Turn its list of every transfer of the token on or off |
| `cleanLog` | Anyone | Remove expired entries of the history log |
| `setProxies`, `giveUpProxy` | The issuer | What the issuer's service is asked |
| `baseTransfer`, `baseSetOrder`, `baseSetOffer`, `baseGetEscrow` | The issuer | The built-in rule, never proxied |
| `issuerEvent` | The issuer | Report a movement in its own books |
| `cancel` | The issuer | Cancel the issuance, for good |
| `sweep` | The issuer; later anyone | Remove what is stored of a cancelled token |
| `setIcon`, `removeIcon` | The issuer | The token's icon |
| `describe` | The issuer | What the token is, in its issuer's words |
| `setMark`, `removeMark` | Any account, for itself | The account's mark |
| `nameKind` | A trustee | Its name for a kind of account it keeps |
| `setHalves` | The issuer | The two tokens the token stands for |
| `setName` | The issuer | Name the token, once |
| `getToken`, `getName`, `getNamed`, `getOffer`, `canReceive` | Anyone | Public reads |
| `getBalance`, `getEscrow` | A party of the address | What is at an address |
| `readAs` | `tokens+1` only | `getEscrow` for a query's asker |

#### init

`init()`

**Brief.** Sets the service up; run once when the package is installed.

**Details.** Writes the settings row (the counter of token numbers). A second call does
nothing. (It declares nothing with the `events` service: the service stores no history
event.)

**Who may call.** Anyone.
**Emits.** Nothing.
**Refused when.** Never by this service's own rules.

Source: `service/src/lib.rs:333`

#### create

`create(precision: Precision, max_issued: Quantity) -> u32`

**Brief.** Creates a token. The sender is its issuer, for good.

**Details.** The token starts with no setting and no right to proxy: its issuer may take from
and freeze any address of it and may cancel it (until it gives those rights up with
`setTokenConf`); anyone may accept it; no action of it is ever routed to the issuer's
service; the issuer reads only the addresses it is a party of. Creating a token accepts it:
the sender's own balance of it is opened, empty.

**Arguments.**

| Argument | Meaning |
|---|---|
| `precision` | Decimal places an amount is shown with, 0 to 8. Never changed |
| `max_issued` | The most that may ever be minted, in the smallest unit; more than 0 |

**Returns.** The new token's number.

**Who may call.** Anyone.

**Effects.** Settings row: `last_token` + 1. New rows: the token's record, its totals (0, 0),
the sender's own balance `{sender, sender, 0}` (amount 0, terms 3), and an entry in the list
of tokens the sender issues.

**Emits.** In this order:

| Event | Readers | When | Fields |
|---|---|---|---|
| `TokenCreated` (log entry: change `created`) | Everybody | Always | token, precision, max_issued, issuer = sender, flags 0 |
| `Accepted` | The sender | Always | token, account = sender, issuer = sender |

**Refused when.**

| Condition | Words |
|---|---|
| `precision` above 8 | "precision too large" (see Open questions 1) |
| `max_issued` is 0 | "amount must be more than zero" |
| The counter of numbers is used up | "no token numbers left" |

**See also.** `createWith`, `createNamed`, `mint`, `setTokenConf`.

Source: `service/src/lib.rs:396`, `core/src/actions.rs:700`; test `core/src/rules.rs:1589`

#### createWith

`createWith(precision: Precision, max_issued: Quantity, settings: TokenSettings,
may_proxy: Proxies) -> u32`

**Brief.** `create`, with the settings and the proxy rights the token starts with.

**Arguments.**

| Argument | Meaning |
|---|---|
| `precision`, `max_issued` | As in `create` |
| `settings` | The token's settings (`TokenSettings`): any of 1 unrecallable, 2 unfreezable, 4 uncancellable, 8 the issuer keeps a history (only with 16), 16 the issuer sees all. 0: none. See [Token settings](#216-token-settings-the-tokens-flags) |
| `may_proxy` | The groups of actions the issuer may come to proxy (`Proxies`): any of 1 transfer, 2 accept, 4 set-up, 8 read. 0: never proxied, open to all |

- Bit 16 of `settings` ("the issuer sees all") is given here or never, and is never taken
  off.
- `may_proxy` is given here or never; later it only loses bits (`giveUpProxy`).
- **A token that may be proxied keeps the issuer's rights and lets it see all**: with
  `may_proxy` not 0, `settings` must have none of 1, 2, 4 and must have 16.

**Who may call.** Anyone.
**Effects.** As `create`, with `flags = settings` and the given `may_proxy`; `proxies`
starts at 0. For a token whose issuer sees all, the sender is also entered in the list of
its holders.

**Emits.** `TokenCreated` (flags = `settings`); then, only where `may_proxy` is not 0,
`ProxiesSet` (public; proxies 0, may_proxy; the log has the creation's entry only);
then `Accepted`.

**Refused when.** As `create`, and:

| Condition | Words |
|---|---|
| A bit of `settings` other than 1, 2, 4, 8, 16 | "no such setting" |
| `settings` with 8 and without 16 | "only a token created to let its issuer see all keeps a history for its issuer" |
| A bit of `may_proxy` above 8 | "the token may not proxy this" |
| `may_proxy` not 0 with a setting 1, 2 or 4, or without 16 | "a proxied token keeps take, freeze, cancel and issuer-sees-all" |

**See also.** `setProxies`, `giveUpProxy`, `setTokenConf`, `allowHolder`.

Source: `service/src/lib.rs:435`, `core/src/actions.rs:700`, `core/src/actions.rs:766`;
tests `core/src/rules.rs:1935`, `core/src/proxies.rs:994`

#### createNamed

`createNamed(precision: Precision, max_issued: Quantity, settings: TokenSettings,
may_proxy: Proxies, name: TokenName) -> u32`

**Brief.** `createWith` and `setName` as one action: a token that has its issuer's name of
it from the start.

**Arguments.** The first four as in `createWith`; `name` as in `setName`.
**Who may call.** Anyone.
**Effects.** As `createWith`, plus the token's name row. All of it or nothing.
**Emits.** The events of `createWith`, then `NameSet` (public).

**Refused when.** As `createWith`, and:

| Condition | Words |
|---|---|
| `name` is the number 0, or a number that is no name's code | "not a token name" |
| The sender has given this name before (to a token it has, or to one since cancelled and swept) | "the issuer has used this name before" |

The name is checked to be free before anything is written. As in `setName`, the service
does not check that the number is the code of a text.

Source: `service/src/lib.rs:462`, `core/src/actions.rs:387`; tests `core/src/tests.rs:1243`,
`service/src/tests.rs:3797`

#### transfer

`transfer(token_id: u32, from: Address, to: Address, amount: Quantity, memo: Memo,
data: bytes, flags: TransferFlags, terms: Terms) -> Seq`

**Brief.** Moves `amount` of a token from one address to another. The one rule that moves
funds. Returns the transfer's number.

**Details.** The transfer is judged in two halves: may the funds leave `from` by the
sender's act, and what happens when they arrive at `to` (land, wait, or refused). The full
rule is in [Transfer](#210-transfer); the arrival setting in
[Accepting a token](#211-accepting-a-token-the-arrival-setting-and-waiting); opening an
escrow in [Escrow](#212-escrow).

**Arguments.**

| Argument | Meaning |
|---|---|
| `token_id` | The number of the token moved; both addresses are read in this token |
| `from` | The address the funds leave. Its row must hold at least `amount`, and the sender must be allowed to take from it (see Who may call) |
| `to` | The address the funds are sent to. Where the transfer waits, they rest at a temporary escrow instead (see Effects) |
| `amount` | How much, in the smallest unit; more than 0 |
| `memo` | Text for people, at most 80 bytes; may be empty |
| `data` | Bytes for programs: empty, or at most 256 bytes of well-formed pjson |
| `flags` | 1 `PROVE`: a merkle event for this transfer. 2 `WAIT`: wait for the receiver. 0: neither |
| `terms` | The terms the sender expects of the escrow at `to`. 0: nothing stated |

Special values of the addresses:

- `from` = `{issuer, issuer, 2}` (unissued): a mint, the issuer's alone.
- `to` = `{issuer, issuer, 3}` (retired): a burn.
- `from` of kind 1: taking a waiting transfer (accepting, refusing, cancelling it); the
  amount must be the whole of it.
- `to` may never be of kind 1 or kind 2.

`terms`, when not 0 and `to` is an escrow, for every sender, the escrow's trustee included:

- a row that exists must have exactly these terms;
- a row this transfer opens under its trustee's offer must open with exactly these;
- a row its trustee opens where it offers nothing for the kind opens **with these terms**
  (they must be terms an escrow can have); with 0 it opens with 3, both may withdraw.

`terms` is not looked at where `to` is an own balance or the retired address.

**Who may call.** The trustee of `from`, if its terms let the trustee withdraw; the
beneficiary of `from`, if its terms let the beneficiary withdraw; the token's issuer for any
address, unless the token is unrecallable.

**Proxied** where `proxies & 1`: the issuer's `onTransfer` is asked after the checks of form
(amount, memo, data, flags, addresses) and after the token's record is read.

**Returns.** The transfer's number (`Seq`): the key of its entry in the history log, read
back with the query service's `transfer`, `transfers`, `transfersOf` and `transfersIn`;
larger than every number before it. `Seq::NONE` (0) where the token routes transfers to its
issuer's service and that service did the transfer itself: nothing moved here and nothing
is logged.

**Effects.** `from` holds `amount` less; `to` holds `amount` more, or, where the transfer
waits, `{sender, receiver, 1, tag}` does, with the transfer's number as the tag (the
trustee of that escrow is the sender of the action). One entry is written to the history
log under the number, with the memo and the data: for a transfer between two own balances
with no memo and no data, 5 rows of 211 bytes, billed to this transaction as 316. Up to two
log entries older than 18 months are removed, and their bytes are credited to this
transaction. From unissued, the token's `issued` rises; to retired, its `retired` rises. A row
left empty is removed unless it is an own balance, has "kept when empty" in its terms, is
frozen, or has a standing order. The token's public totals are updated where the movement
counts. No orders are changed.

**Emits.** In this order:

| Event | Readers | When |
|---|---|---|
| `DayClosed` (and one row of `DayTable`) | Everybody | This is the first counted movement of a new day |
| `Transferred` (and the transfer's log entry) | The accounts of `from` and of where the funds are now; also the issuer of a token whose issuer sees all | Always |
| `Supply` | Everybody | The funds left unissued or arrived at retired |
| [merkle event `proven`](#proven-merkle-event) | Public | `flags & 1`, or the row at `from` has a standing order |

In `Transferred`: `seq` is the transfer's number; `from` and `to` are the two addresses,
`to` being where the funds are now (the temporary escrow if the transfer waits); `from_terms` and `to_terms` are the terms of
those rows where they are escrows and 0 for an own balance, unissued and retired; `amount`,
`flags`, `memo` and `data` are as sent; `by` is the sender.

**Refused when.** The table follows the order of the checks; the first that fails names the
error. (An address is 25 fixed bytes, so there is no tag text to refuse before the checks
begin: an action whose arguments do not unpack is refused by the platform.)

| Condition | Words |
|---|---|
| `amount` is 0 | "amount must be more than zero" |
| `memo` is longer than 80 bytes | "memo longer than 80 bytes" |
| `data` is longer than 256 bytes | "data longer than 256 bytes" |
| `data` is not empty and not well-formed pjson | "data is not valid pjson" |
| `flags` has a bit other than 1 and 2 | "no such transfer flags" |
| `from` or `to` is not well formed | "not an address" |
| `from` equals `to` | "from and to are the same" |
| `to` is of kind 1 or 2 | "this kind of address cannot be named here" |
| No such token | "token not found" |
| The token is cancelled | "this token is cancelled" |
| *Leaving.* `from` is retired | "the sender may not take from this address" |
| `from` is unissued and the sender is not the issuer | "only the token's owner may do this" |
| `from` is unissued and `amount` is more than is left to issue | "max issued supply exceeded" |
| The sender is no party of `from` and has no issuer's right | "not authorized" |
| `from` has no row | "insufficient balance" |
| `from` is frozen (and the sender is not the issuer by right) | "this address is frozen" |
| The sender's withdraw bit is not in the row's terms | "the sender may not take from this address" |
| The row is all-or-nothing and `amount` is less than all | "these funds leave only in full" |
| `amount` is more than the row holds | "insufficient balance" |
| *Arriving.* `flags & 2` and `to` is retired | "an escrow cannot acknowledge a transfer" |
| `to` is retired and names an account that is not the issuer | "not an address" |
| `to` is frozen | "this address is frozen" |
| `flags & 2` and `to` is an escrow | "an escrow cannot acknowledge a transfer" |
| Funds would land in an own balance that has no row | "the account has not accepted this token" |
| The receiving account does not exist | "account does not exist" |
| The receiver's arrival setting is reject | "the receiver rejects this token" |
| `to` has no row, its trustee offers nothing, and the sender is not its trustee | "no such escrow, and the trustee does not offer one" |
| The trustee opening a row has not accepted the token | "the account has not accepted this token" |
| The trustee's stated opening `terms` are not escrow terms | "no such escrow terms" |
| `terms` is stated and differs from the row's or the offer's | "the address's terms are not the terms the depositor expects" |
| A stranger pays into an escrow whose terms lack "others may deposit" | "the trustee has not opened this escrow to deposits" |
| A stranger pays into an escrow its beneficiary could withdraw, and the beneficiary rejects the token | "the receiver rejects this token" |
| The amount at the destination would pass 2^64 - 1 | "amount too large" |

**See also.** `mint`, `burn`, `canReceive`, `setState`, `setOffer`, `setOrder`,
`baseTransfer`.

Source: `service/src/lib.rs:634`, `core/src/actions.rs:1060`, `core/src/actions.rs:807`,
`core/src/actions.rs:933`; tests `core/src/rules.rs:398`, `core/src/rules.rs:592`,
`core/src/rules.rs:3028`, `service/src/tests.rs:540`

#### mint

`mint(token_id: u32, amount: Quantity, memo: Memo) -> Seq`

**Brief.** The issuer issues `amount` to its own balance. Returns the transfer's number.

**Details.** The transfer rule from `{sender, sender, 2}` (unissued) to the sender's own
balance, with no data, flags 0 and terms 0. It is never proxied, even where the token
proxies transfers.

**Arguments.** `amount`: in the smallest unit, more than 0, at most `max_issued` less
`issued`. `memo`: at most 80 bytes; in the event and in the log entry.

**Who may call.** The token's issuer.
**Effects.** The token's `issued` and the issuer's balance each rise by `amount`.

**Emits.** `Transferred` (from `{issuer, issuer, 2}`, to `{issuer, issuer, 0}`, both terms
0, flags 0, by the issuer; to the issuer), then `Supply` (public). `DayClosed` first, where
the mint is the first movement of a new day.

**Refused when.** "token not found"; "this token is cancelled"; "only the token's owner may
do this"; "max issued supply exceeded"; "amount must be more than zero"; "memo longer than
80 bytes"; "this address is frozen" (the issuer's own balance is frozen and the token is
unrecallable, so the freeze binds the issuer); "amount too large" (the balance would pass
2^64 - 1).

**See also.** `transfer` (to issue straight to another address), `burn`.

Source: `service/src/lib.rs:507`, `core/src/actions.rs:284`; test `core/src/rules.rs:2912`

#### burn

`burn(token_id: u32, amount: Quantity, memo: Memo) -> Seq`

**Brief.** The sender destroys `amount` of its own balance. Returns the transfer's number
(`Seq::NONE`, 0, where the issuer's service did it).

**Details.** The transfer rule from the sender's own balance to `{issuer, issuer, 3}`
(retired), with no data, flags 0 and terms 0. Nothing ever leaves the retired address.
**Proxied** like `transfer` (`proxies & 1`).

**Who may call.** Any account, from its own balance.
**Effects.** The sender's balance falls and the token's `retired` rises by `amount`.

**Emits.** `DayClosed` first, where the burn is the first movement of a new day; `Transferred`
(to `{issuer, issuer, 3}`; to the sender and the issuer); then `Supply` (public); the
[merkle event `proven`](#proven-merkle-event) where the sender's balance has a standing order.

**Refused when.** As `transfer` from an own balance: "insufficient balance", "this address is
frozen", "amount must be more than zero", "memo longer than 80 bytes", "token not found",
"this token is cancelled".

Source: `service/src/lib.rs:535`, `core/src/actions.rs:304`; tests
`core/src/rules.rs:2912`, `core/src/rules.rs:2830`

#### accept

`accept(token_id: u32)`

**Brief.** The sender accepts the token: it agrees to the issuer's terms and its own balance
is opened.

**Details.** Accepting is what lets an account hold the token at all: its own balance, and
anything it keeps for others as a trustee. The balance row is opened empty, with others'
deposits set to wait ("ask"), and is never removed. Accepting again does nothing.

The issuer's say, only while accept is in the token's `may_proxy` (bit 2):

| What the issuer recorded (`allowHolder`, `denyHolder`) | `proxies & 2` | Result |
|---|---|---|
| Rejected | Either | Refused |
| Approved | Either | Accepted, nobody asked |
| Nothing | Clear | Accepted |
| Nothing | Set | The issuer's `onAccept(token_id, account)` is asked |

`onAccept` aborts (refused with its words), answers "continue" (the balance is opened), or
answers "handled" (no balance row is opened here; the issuer keeps its own record).

**Who may call.** Any account, for itself.
**Effects.** New row `{sender, sender, 0}`: amount 0, terms 3, orders 0. For a token whose
issuer sees all, an entry in the list of its holders.

**Emits.** `Accepted` (a UI event only; it is not stored): token, account = sender, and
`issuer` = the
token's issuer where the event is also for it (a token whose issuer sees all), else 0. Read
by the sender, and by that issuer. Nothing where the balance already existed.

**Refused when.**

| Condition | Words |
|---|---|
| No such token | "token not found" |
| Cancelled | "this token is cancelled" |
| The issuer rejected the sender in advance | "the issuer has rejected this account" |
| The issuer's service refuses | The words of that service |

**See also.** `setState`, `allowHolder`, `denyHolder`, `transfer`.

Source: `service/src/lib.rs:1038`, `core/src/actions.rs:1222`, `core/src/actions.rs:1254`;
tests `core/src/rules.rs:781`, `core/src/rules.rs:1718`, `service/src/issuer_tests.rs:235`

#### setState

`setState(token_id: u32, state: u8)`

**Brief.** What happens, from now on, to deposits by other accounts into the sender's own
balance of this token.

**Arguments.**

| `state` | Name | A deposit by another account |
|---|---|---|
| 0 | ask | Waits in `{depositor, sender, 1, tag}` until the sender takes it |
| 1 | accept | Lands, unless the transfer has the wait flag |
| 2 | reject | Refused: "the receiver rejects this token" |

**Details.** Stored as two bits of the terms of the sender's own balance (4 for accept, 16
for reject). It does not bind what the account sends itself, nor funds that come back from
an address the account was the trustee of: those always land. What the account already
holds and what already waits are untouched. Never proxied. The issuer's rights do not
override it.

**Who may call.** An account that has accepted the token.
**Emits.** `StateSet` (account, token, state), to the sender alone, where the state changed.

**Refused when.** "no such state" (`state` above 2); "token not found"; "this token is
cancelled"; "the account has not accepted this token".

Source: `service/src/lib.rs:1142`, `core/src/actions.rs:1320`; tests
`core/src/tests.rs:505`, `core/src/rules.rs:1557`

#### setOffer

`setOffer(token_id: u32, kind: Kind, terms: optional Terms)`

**Brief.** The sender, as a trustee, offers escrows of one kind in this token to anyone, on
these terms; or withdraws the offer.

**Details.** An offer is the trustee's standing consent to rows being opened in its
namespace by others. With an offer for `kind`, a deposit by the beneficiary into
`{sender, beneficiary, kind[, tag]}` opens that row, and so does a stranger's deposit where
the offered terms include "others may deposit" (4). The row always opens with the offer's
terms, never the depositor's. Without an offer, only the trustee's own transfer or
`setOrder` opens a row of that kind. Escrows already open keep the terms they opened with.

**Arguments.**

| Argument | Meaning |
|---|---|
| `kind` | The address type offered: 0, or 16 to 255 |
| `terms` | The terms a new escrow opens with: at least one of 1 and 2, and no bit but 1, 2, 4, 8, 32, 64 (see [Terms](#213-terms)). **None: the offer is withdrawn** |

**Who may call.** Any account that has accepted the token (needed only to make an offer, not
to withdraw one).
**Proxied** where `proxies & 4`: the issuer's `onSetOffer` is asked first.
**Effects.** The offer row `(sender, token, kind)` is written or removed.
**Emits.** `OfferSet` (trustee, token, kind, terms or none), public, where the offer
changed.

**Refused when.**

| Condition | Words |
|---|---|
| No such token; cancelled | "token not found"; "this token is cancelled" |
| `kind` from 1 to 15 | "this kind of address cannot be named here" |
| `terms` has a bit that cannot be offered, or neither withdraw bit | "no such escrow terms" |
| The sender has not accepted the token | "the account has not accepted this token" |

**See also.** `getOffer`, `setOrder`, `transfer`.

Source: `service/src/lib.rs:1179`, `core/src/actions.rs:1350`; tests
`core/src/rules.rs:950`, `core/src/rules.rs:1259`

#### setOrder

`setOrder(token_id: u32, address: Address, on: bool, terms: optional Terms)`

**Brief.** Sets or clears the sender's own standing order on an address; and, where the
address has no row, is how its trustee sets an escrow up before it is funded, with its
order on it or empty with none.

**Details.** A standing order means: every transfer out of the address emits a merkle
event, whoever makes it. Each party has its own bit: the trustee's call changes `orders`
bit 1, the beneficiary's bit 2, and an account that is both changes both. It moves no funds
and never changes the freeze bit.

Where the address has **no row** and `on` is true, the call opens the row, empty, with the
sender's order set. Only the address's trustee may do that, and it must have accepted the
token. The order keeps the empty row; clearing the order later removes an empty row again
(unless its terms keep it at zero, or it is frozen).

Where the address has **no row**, `on` is false and `terms` are given, the trustee's call
opens the row **empty, with no standing order on it**: there is no proof order to clear
afterwards. The terms must have the bit that keeps the row at zero (32), because a row
with nothing in it and no order is otherwise not stored. With `on` false and no `terms`,
or by the beneficiary, nothing happens.

**Arguments.**

| Argument | Meaning |
|---|---|
| `address` | The address the order is on. Not unissued or retired |
| `on` | `true`: set the sender's own order bit. `false`: clear it |
| `terms` | Only for opening a row: the terms it opens with. None: see below |

What `terms` does:

| The row | The trustee offers the kind | `terms` |
|---|---|---|
| Exists | Either | Must be none, or exactly the row's terms |
| Absent | Yes | None, or exactly the offer's terms; the row opens with the offer's |
| Absent | No | Given: the row opens with them. None: it opens with 3 |

Special cases that do nothing and are not errors: `on = false` where there is no row and
no `terms` are given (or the sender is the beneficiary); setting a bit that is set;
clearing one that is clear.

**Who may call.** The trustee or the beneficiary of `address`. Not the issuer (it has no
order bit; it uses the `PROVE` flag on its own transfers).
**Proxied** where `proxies & 4`: the issuer's `onSetOrder` is asked first.

**Emits.** `OrdersSet` (token, addr, terms, orders), to the accounts of the address, where
the orders changed or the row was opened (orders 0 for a row opened empty). `terms` is the row's terms (0 for an own balance); `orders` is the whole
new byte.

**Refused when.**

| Condition | Words |
|---|---|
| `address` not well formed, or unissued or retired | "not an address" |
| No such token; cancelled | "token not found"; "this token is cancelled" |
| The sender is no party of the address | "not authorized" |
| `terms` given and not the row's, not the offer's, or not escrow terms | "no such escrow terms" |
| Opening a row of kind 1 | "this kind of address cannot be named here" |
| Opening an own balance (that is `accept`'s work) | "the account has not accepted this token" |
| Opening a row as its beneficiary | "no such escrow, and the trustee does not offer one" |
| The opening trustee has not accepted the token | "the account has not accepted this token" |
| The beneficiary of a row to open does not exist | "account does not exist" |
| `on` false, opening a row with terms that lack 32 | "an escrow opened empty needs the term that keeps it at zero (32)" |

**See also.** `transfer` (flag `PROVE`), `setOffer`, `freeze`.

Source: `service/src/lib.rs:967`, `core/src/actions.rs:1425`; tests
`core/src/rules.rs:2322`, `core/src/rules.rs:2433`, `core/src/rules.rs:1259`

#### freeze

`freeze(token_id: u32, address: Address, frozen: bool)`

**Brief.** The token's issuer freezes or unfreezes one address.

**Details.** While an address is frozen, a transfer from it or to it by anybody but the
issuer acting by its right is refused with "this address is frozen" (it never waits), and
its row is kept even when empty. The issuer's own transfers go through and the bit stays
set; the issuer of an unrecallable token is bound like anyone. A freeze is per address: it
does not cover the account's other addresses. Only an address with a row can be frozen.

**Arguments.** `address`: an own balance, an escrow or a waiting transfer that has a row.
`frozen`: `true` sets `orders` bit 4, `false` clears it. Freezing what is frozen, and
unfreezing where there is no row, do nothing.

**Who may call.** The token's issuer. Never proxied.
**Emits.** `OrdersSet` (to the accounts of the address) where the bit changed.

**Refused when.**

| Condition | Words |
|---|---|
| No such token; cancelled | "token not found"; "this token is cancelled" |
| The sender is not the issuer | "only the token's owner may do this" |
| `address` not well formed, or unissued or retired | "not an address" |
| Freezing, and the token is unfreezable | "token is unfreezable" |
| Freezing an own balance that has no row | "the account has not accepted this token" |
| Freezing an escrow that has no row | "no such escrow, and the trustee does not offer one" |

Source: `service/src/lib.rs:1003`, `core/src/actions.rs:1533`; tests
`core/src/rules.rs:1012`, `core/src/rules.rs:1075`, `core/src/rules.rs:1140`

#### allowHolder

`allowHolder(token_id: u32, account: AccountNumber)`

**Brief.** The issuer approves an account before it accepts the token: the account's
`accept` then succeeds without the issuer's service being asked.

**Details.** One of three verbs over the issuer's record for an account (`HolderTable`):
`allowHolder` records "approved", `denyHolder` records "rejected", `forgetHolder` takes the
record away. The record is read only by `accept`. It binds only while accept is in the
token's `may_proxy` (bit 2): once the token is open to all, no record is made. None of the
three does anything to what an account already holds. Recording what is recorded already
does nothing.

**Arguments.** `account`: whom the record is about. It must exist where a record is first
made.

**Who may call.** The token's issuer. Never proxied.
**Emits.** `HolderSet` (token, account, issuer, holder 1), to the account and the issuer,
where the record changed.

**Refused when.**

| Condition | Words |
|---|---|
| No such token; cancelled | "token not found"; "this token is cancelled" |
| The sender is not the issuer | "only the token's owner may do this" |
| The token has no accept bit (2) in `may_proxy` | "the token is open to all" |
| A first record for an account that does not exist | "account does not exist" |

**See also.** `denyHolder`, `forgetHolder`, `accept`.

Source: `service/src/lib.rs:1066`, `core/src/actions.rs:1285`; tests
`core/src/rules.rs:1719`, `service/src/tests.rs:4351`

#### denyHolder

`denyHolder(token_id: u32, account: AccountNumber)`

**Brief.** The issuer rejects an account before it accepts the token: the account's `accept`
then fails ("the issuer has rejected this account").

**Details.** An account that accepted before keeps what it holds and goes on using it; the
issuer's tool there is `freeze`. When it binds: as `allowHolder`.

**Arguments.** `account`: as in `allowHolder`.
**Who may call.** The token's issuer. Never proxied.
**Emits.** `HolderSet` (holder 2), to the account and the issuer, where the record changed.
**Refused when.** As `allowHolder`.
**See also.** `allowHolder`, `forgetHolder`, `freeze`.

Source: `service/src/lib.rs:1088`, `core/src/actions.rs:1285`; tests
`core/src/rules.rs:1719`, `service/src/tests.rs:4351`

#### forgetHolder

`forgetHolder(token_id: u32, account: AccountNumber)`

**Brief.** The issuer takes away what it recorded for an account.

**Details.** Nothing is recorded for the account from now on: its `accept` asks the issuer's
service where accept is proxied, and otherwise succeeds. It is never refused for a token
that is open to all: it is how the records of such a token are cleared. With no record there
is nothing to do and nothing is emitted.

**Arguments.** `account`: the account whose record goes.
**Who may call.** The token's issuer. Never proxied.
**Emits.** `HolderSet` (holder 0), to the account and the issuer, where a record was removed.
**Refused when.** "token not found"; "this token is cancelled"; "only the token's owner may
do this".
**See also.** `allowHolder`, `denyHolder`, `sweep` (which removes the records of a cancelled
token).

Source: `service/src/lib.rs:1113`, `core/src/actions.rs:1285`; tests
`core/src/rules.rs:1719`, `service/src/tests.rs:4351`

#### setTokenConf

`setTokenConf(token_id: u32, setting: TokenSettings)`

**Brief.** The issuer turns settings of its token on: it gives rights up, for good.

**Arguments.** `setting`: the bits to turn ON, by value, the same values `createWith` takes
and `TokenRow.flags` shows. One of 1, 2, 4, or several together (3, 5, 6, 7).

| Value | Setting | Once on |
|---|---|---|
| 1 | unrecallable | The issuer takes and deposits only as any party; a freeze binds it |
| 2 | unfreezable | The issuer no longer freezes (it may still unfreeze) |
| 4 | uncancellable | The issuer cannot cancel the issuance |
| 8 | keeps history | Refused here, alone or with others: it goes on and off with `setHistory` |
| 16 | issuer sees all | Refused here, alone or with others: fixed at creation |

**Details.** A bit that is on already is nothing new. Nothing turns a setting off: there is
no argument for it. None can be set while the token may still proxy anything (`giveUpProxy`
first).

**Who may call.** The token's issuer. Never proxied.
**Emits.** `TokenFlagsSet` (token, the whole settings byte), public, once for the call where
the byte changed (with the log entry: change `settings`, value the whole byte); nothing
where every bit named was on already.

**Refused when.**

| Condition | Words |
|---|---|
| No such token; cancelled | "token not found"; "this token is cancelled" |
| The sender is not the issuer | "only the token's owner may do this" |
| `setting` 0, or with any bit other than 1, 2, 4, 8, 16 | "no such setting" |
| `setting` with 16 | "this setting is fixed when the token is created" |
| `setting` with 8 | "this setting is turned on and off with setHistory" |
| The token may still proxy something | "give up every proxy right first" |

Source: `service/src/lib.rs:1213`, `core/src/actions.rs:1593`; tests
`core/src/tests.rs:263`, `service/src/tests.rs:4511`

#### setHistory

`setHistory(token_id: u32, on: bool)`

**Brief.** The issuer turns its list of every transfer of its token on or off.

**Details.** The setting is `TokenSettings::KEEPS_HISTORY` (8). While it is on, every log
entry of the token (transfer, sweep, change) is also listed for the issuer, at one more
row of 23 bytes each (billed 37), paid by the transaction that makes the entry. The issuer
reads the list with the query `tokenHistory`. Entries are listed from the moment it is on,
never the ones before. Turning it off removes none; the list is read only while it is on,
and what was listed is read again when it is turned back on, until it expires. What it is
already changes nothing and emits nothing.

**Who may call.** The token's issuer, of a token created to let its issuer see all (16).
While the token is proxied or not: it gives no right up. Never proxied.
**Emits.** `TokenFlagsSet` (token, the whole settings byte), public, where it changed. The
log gets a change entry (`historyOn` or `historyOff`), which is listed for the issuer
either way.

**Refused when.**

| Condition | Words |
|---|---|
| No such token; cancelled | "token not found"; "this token is cancelled" |
| The sender is not the issuer | "only the token's owner may do this" |
| The token does not let its issuer see all | "only a token created to let its issuer see all keeps a history for its issuer" |

Source: `service/src/lib.rs` (`setHistory`), `core/src/actions.rs` (`set_history`); tests
`core/src/log_tests.rs`, `service/src/history_tests.rs`

#### cleanLog

`cleanLog(n: u32) -> u32`

**Brief.** Removes expired entries of the history log. Returns how many it removed.

**Details.** An entry is expired when it is 18 months old: 548 days, counted from the
entry's own block to this one. Up to `n`, at most 64, are removed, oldest first, each with
its index rows. Every new entry removes up to two by itself; this is for whoever wants the
rest gone. The time is this action's own number's (no row is read for it). A transfer that
still waits keeps its address row and its funds when its entry goes; its memo and data go
with the entry.

**Arguments.** `n`: the most entries to remove. Above 64 it is taken as 64. 0, or nothing
expired, answers 0.

**Who may call.** Anyone. The bytes freed are credited to the caller's transaction (its
payer), not to whoever wrote the entries.
**Emits.** Nothing.
**Refused when.** Never.

Source: `service/src/lib.rs` (`cleanLog`), `core/src/log.rs` (`prune`, `first_kept`),
`service/src/history.rs` (`clean`); tests `core/src/log_tests.rs`,
`service/src/history_tests.rs`

#### setProxies

`setProxies(token_id: u32, proxies: Proxies)`

**Brief.** The issuer says which groups of the token's actions ask its service first, from
now on.

**Arguments.** `proxies`: the **whole new value** of the token's `proxies` byte (not bits to
add): any of 1 transfer and burn, 2 accept, 4 `setOrder` and `setOffer`, 8 `getBalance` and
`getEscrow`. Every bit must be in the token's `may_proxy`. 0 stops all proxying for now.

**Who may call.** The token's issuer. Never proxied itself.
**Emits.** `ProxiesSet` (token, proxies, may_proxy), public, where the value changed (with
the log entry: change `proxies`, value `proxies | may_proxy << 8`).
**Refused when.** "token not found"; "this token is cancelled"; "only the token's owner may
do this"; "the token may not proxy this" (a bit above 8, or outside `may_proxy`).

Source: `service/src/lib.rs:805`, `core/src/actions.rs:1693`; test
`core/src/proxies.rs:226`

#### giveUpProxy

`giveUpProxy(token_id: u32, bits: Proxies)`

**Brief.** The issuer gives up, for good, the right to proxy these groups.

**Arguments.** `bits`: the groups given up (the bits of `setProxies`). They are removed
from `may_proxy` and from `proxies`. **With 0 nothing is given up and the call acts as
`setProxies(token_id, 0)`**: `proxies` becomes 0 (all proxying stops for now), `may_proxy` is
unchanged, and `ProxiesSet` is emitted if `proxies` was not 0.

**Details.** A token whose `may_proxy` is 0 is never routed to its issuer's service again,
and may then give up taking, freezing and cancelling (`setTokenConf`). Giving up bit 2
makes the token open to all.

**Who may call.** The token's issuer.
**Emits.** `ProxiesSet`, as `setProxies`, where anything changed.
**Refused when.** "token not found"; "this token is cancelled"; "only the token's owner may
do this"; "the token may not proxy this" (a bit above 8).

Source: `service/src/lib.rs:831`, `core/src/actions.rs:1693`; test
`core/src/proxies.rs:994`

#### baseTransfer

`baseTransfer(token_id, from, to, amount, memo, data, flags, terms) -> Seq`

**Brief.** `transfer` as the built-in rule alone, never proxied, for the token's issuer.

**Details.** This is how an issuer's service moves funds in this service's ledger from
inside its `onTransfer` handler or at any other time: a fee, a seizure, a movement it
decided on. Its whole authentication is "the sender is the token's issuer". It runs the
ordinary rule with the issuer as sender, so by the issuer's right it takes from any address
of the token; what arrives at an account's own balance still lands, waits (under the
issuer) or is refused as that account set.

**Arguments, returns, effects, events.** Those of `transfer`: it returns the transfer's
number and writes its log entry.
**Who may call.** Only the token's issuer, and only while the token proxies transfers
(`proxies & 1`).
**Refused when.** As `transfer`, and: "only the token's owner may do this"; "this action of
the token is not proxied".

Source: `service/src/lib.rs:673`, `core/src/actions.rs:331`; tests
`core/src/proxies.rs:732`, `core/src/proxies.rs:879`,
`service/src/issuer_tests.rs:352`

#### baseSetOrder

`baseSetOrder(token_id: u32, address: Address, on: bool, terms: optional Terms)`

**Brief.** `setOrder` as the built-in rule alone, never proxied, for the token's issuer.

**Arguments, effects, events.** Those of `setOrder`, including the meaning of `on` and
`terms`; the issuer is the sender and must still be a party of `address`.
**Who may call.** Only the token's issuer, and only while the token proxies set-up
(`proxies & 4`).
**Refused when.** As `setOrder`, and: "only the token's owner may do this"; "this action of
the token is not proxied".

Source: `service/src/lib.rs:704`, `core/src/actions.rs:370`; test
`core/src/proxies.rs:732`

#### baseSetOffer

`baseSetOffer(token_id: u32, kind: Kind, terms: optional Terms)`

**Brief.** `setOffer` as the built-in rule alone, never proxied, for the token's issuer.

**Arguments, effects, events.** Those of `setOffer`; the offer is the issuer's own, as a
trustee.
**Who may call.** Only the token's issuer, and only while the token proxies set-up
(`proxies & 4`).
**Refused when.** As `setOffer`, and: "only the token's owner may do this"; "this action of
the token is not proxied".

Source: `service/src/lib.rs:722`, `core/src/actions.rs:367`; test
`core/src/proxies.rs:732`

#### baseGetEscrow

`baseGetEscrow(token_id: u32, address: Address) -> Escrow`

**Brief.** What this service's own ledger holds at any address of the token, for the token's
issuer.

**Details.** `getEscrow` without asking the issuer's `onRead`, and for any address of the
token, not only those the issuer is a party of. Changes nothing. A cancelled token is still
answered.

**Who may call.** Only the token's issuer, and only while the token proxies reads
(`proxies & 8`).
**Refused when.** "not an address"; "token not found"; "only the token's owner may do
this"; "this action of the token is not proxied".

Source: `service/src/lib.rs:739`, `core/src/actions.rs:1795`; test
`core/src/proxies.rs:449`

#### issuerEvent

`issuerEvent(token_id: u32, from: Address, to: Address, amount: Quantity, memo: Memo,
data: bytes) -> Seq`

**Brief.** The issuer of a token whose transfers its own service runs reports a movement in
its own books, as this service's transfer event.

**Details.** Pages subscribe to the events of `tokens`, so an issuer that keeps balances in
its own tables cannot tell them of a movement itself. This action emits the ordinary
`Transferred` for that token with `flags` 128 (`BY_ISSUER`), a value no caller can pass to
`transfer` and no movement made by this service has. It changes no address row, counts in
no total, and is never a merkle event. It takes one number, which it returns, and writes
one log entry under it, marked with flags 128: it is in the history of the accounts of both
addresses.

**Arguments.** `from`, `to`: the two addresses as the issuer tells them (checked for form
only). `amount`: more than 0. `memo`: at most 80 bytes. `data`: empty or at most 256 bytes
of well-formed pjson.

**Who may call.** Only the token's issuer, and only while the token proxies transfers
(`proxies & 1`).
**Emits.** `Transferred` (and the log entry): `seq` the entry's number, flags 128, both
terms 0, `by` the issuer;
to the accounts of both addresses and the issuer. A view shows it as history and changes no
amount for it.

**Refused when.** "amount must be more than zero"; "memo longer than 80 bytes"; "data longer
than 256 bytes"; "data is not valid pjson"; "not an address"; "token not found"; "this token
is cancelled"; "only the token's owner may do this"; "this action of the token is not
proxied".

Source: `service/src/lib.rs:766`, `core/src/actions.rs:1731`; tests
`core/src/proxies.rs:1650`, `service/src/issuer_tests.rs:536`

#### cancel

`cancel(token_id: u32, days: u8)`

**Brief.** The issuer cancels the issuance, for good.

**Details.** From this block on every action of the token is refused for everybody, the
issuer and its base actions included, with "this token is cancelled". Holders lose what
they held; there is no payout. What still answers: `getToken` (with `cancelled` set),
`getBalance`, `getEscrow` and `baseGetEscrow`. What is stored is removed with `sweep`.

**Arguments.** `days`: how long only the issuer may sweep, 0 to 30. The token's `cancelled`
becomes the block's time plus `days` × 86,400 seconds: the deadline. (The block's time is
the high half of the number the change's log entry takes.)

**Who may call.** The token's issuer, unless the token is uncancellable.
**Emits.** `Cancelled` (token, deadline), public (with the log entry: change `cancelled`,
value the deadline).

**Refused when.** "token not found"; "this token is cancelled" (already); "only the token's
owner may do this"; "token is uncancellable"; "at most 30 days".

Source: `service/src/lib.rs:858`, `core/src/actions.rs:1843`; tests
`core/src/cancel.rs:164`, `core/src/cancel.rs:410`, `service/src/issuer_tests.rs:1470`

#### sweep

`sweep(token_id: u32, rows: list of Address, offers: list of OfferKey,
holders: list of AccountNumber, record: bool)`

**Brief.** Removes what is stored of a cancelled token: the things the caller names, at most
32 in one call.

**Details.** An action never walks a table, so the caller names what goes; the query
service lists what is left. An item that is not stored is skipped without error (two
sweepers may race). What becomes of the storage freed is the rule of the network's billing
service, which is outside this package (see Open questions).

**Arguments.**

| Argument | Meaning |
|---|---|
| `rows` | Addresses whose rows are removed, with whatever they hold. Each lowers the token's `issued` by its amount |
| `offers` | Offers of the token to remove, each by trustee and kind |
| `holders` | Accounts whose record by the issuer (`allowHolder`, `denyHolder`) is removed |
| `record` | `true`: remove the token's record, totals, icon and name, and its entry in the issuer's list. Taken only when no funds are left (`issued == retired`). Done after the other items of the call |

**Who may call.**

| The token | Who |
|---|---|
| Cancelled, before its deadline | The issuer |
| Cancelled, from its deadline | Anyone |
| Its record already removed (a number that was once a token) | Anyone, at any time |

**Logs.** Per row removed that held funds, one entry (`Swept`: token, address, amount, by
the sweeper), listed for the row's accounts; a row that held nothing gets none. For the
record, one change entry (`removed`), listed for the issuer; the token's day rows are
removed with the record.

**Emits.** Per row removed, `Swept` (token, addr) to the row's accounts. Per offer,
`OfferSet` with no terms (public). Per holder record, `HolderSet` with holder 0, to the
account and the issuer (to the account alone where the record is gone). For the record,
`TokenRemoved` (public). And `Supply` (public) where rows that held funds were removed and
the record stays.

**Refused when.**

| Condition | Words |
|---|---|
| More than 32 items | "too many rows in one sweep" |
| The token is not cancelled | "this token is not cancelled" |
| Before the deadline, by anyone but the issuer | "only the issuer sweeps before the deadline" |
| No record, and the number was never a token | "token not found" |
| `record` for a record already gone | "token not found" |
| A row's address not well formed, or unissued or retired | "not an address" |
| `record` while funds are left | "funds of this token are left" |

Source: `service/src/lib.rs:899`, `core/src/actions.rs:1877`; tests
`core/src/cancel.rs:507`, `core/src/cancel.rs:584`, `core/src/cancel.rs:918`

#### setIcon

`setIcon(token_id: u32, handle: 36 bytes)`

**Brief.** Sets the token's icon, or puts another in its place. The icon is the handle of an
image file in the content store (the Files app, `ipfs`).

**Arguments.** `handle`: the 36 bytes of the file's content id (`psibase::PackageHandle`,
what `psibase::files_format::Cid::to_bytes` gives: version 1, codec 0x55 or 0x70, 0x12,
0x20, then the 32 bytes of the sha-256). Whoever sends this stored the file first and has
its handle from the store. The image itself is never given to this service.

**Details.** The file must be in the store and at most 32 KiB (32,768 stored bytes): the
service asks the store for the file's size (the Files app's query service, `ipfs+1`:
`fileSize(handle)`, which answers inside a transaction for a file every node has a record
of) and refuses a handle the store has no file under, or a larger file. It does not know
what kind of image the bytes are (the wallet's plugin checks what a person uploads: png,
jpeg or webp). The handle is kept in a row of its own (`IconTable`), which no transfer
reads. A page asks for the image through its own host, at
`/proxy/ipfs/ipfs/<the handle as text>`; the file is asked for when the icon is set, and
one taken out of the store later is shown as no icon. Setting the handle the token has
already changes nothing, emits nothing and asks the store nothing.

**Who may call.** The token's issuer, at any time while the token is live.
**Emits.** `IconSet` (token, handle), public, where the handle changed.
**Refused when.** "not a content id"; "token not found"; "this token is cancelled"; "only
the token's owner may do this"; "the icon's file is not in the file store: store it first";
"an icon's file is at most 32,768 bytes".
**See also.** `removeIcon`; the query field `Token.icon`; the plugin method `set_icon`.

Source: `service/src/lib.rs:1248`, `core/src/actions.rs:1628`, `core/src/lib.rs:55`
(`is_content_id`); tests `core/src/tests.rs:177`, `service/src/tests.rs:4183`

#### removeIcon

`removeIcon(token_id: u32)`

**Brief.** Takes the token's icon away.

**Details.** Removes the token's row of `IconTable`. The file is the content store's and is
not touched by this service (the wallet's plugin takes it out of the user's files).
**Who may call.** The token's issuer.
**Emits.** `IconRemoved` (token), public.
**Refused when.** "token not found"; "this token is cancelled"; "only the token's owner may
do this"; "token has no icon".

Source: `service/src/lib.rs:1263`, `core/src/actions.rs:1650`; tests
`core/src/tests.rs:177`, `service/src/tests.rs:4183`

#### describe

`describe(token_id: u32, display_name: String, description: String, rim: String)`

**Brief.** What the token is, in its issuer's words: three short texts a wallet shows beside
the token's unique name.

**Arguments.**

| Argument | Bound | Meaning |
|---|---|---|
| `display_name` | at most 32 bytes | What the issuer calls the token ("Bond due 13 December 2027") |
| `description` | at most 60 characters (so at most 240 bytes) | What the token is |
| `rim` | at most 16 bytes | The words on its coin's rim ("2027 · 12 · 13") |

**Details.** Each text is one line of UTF-8: a control character (U+0000 to U+001F, U+007F
to U+009F) or a line or paragraph separator (U+2028, U+2029) is refused, and nothing else
about the text is judged (marks that turn the direction of writing are the showing
program's to deal with). The bounds and the one-line rule are
checked before anything is read. The three are given together and replace what was said
before; an empty text is none, and three empty texts remove the row. The texts are kept in
a row of their own (`WordsTable`), which no transfer reads. **None is unique and none is the
token's identity**: a view shows them as text beside `issuer.name`, never in its place and
never as an account. Sending the words the token has already changes nothing, logs nothing
and emits nothing.

**Who may call.** The token's issuer, at any time while the token is live.
**Emits.** `Described` (the token's number alone), public, where the words changed.
**Log.** A change `described` (value 0), where the words changed.
**Refused when.** "display name longer than 32 bytes"; "description longer than 60
characters"; "rim longer than 16 bytes"; "not one line of text"; "token not found"; "this
token is cancelled"; "only the token's owner may do this".
**See also.** The query field `tokensDisplay`; `WordsTable`.

Source: `service/src/lib.rs` (`describe`), `core/src/actions.rs` (`describe`),
`core/src/lib.rs` (`one_line`, `MAX_DISPLAY_NAME`, `MAX_DESCRIPTION_CHARS`, `MAX_RIM`);
tests `core/src/tests.rs`
(`a_tokens_words_are_its_issuers_three_lines_each_held_to_its_bound`),
`service/src/display_tests.rs`
(`a_tokens_words_are_its_issuers_three_lines_each_within_its_bound`)

#### setMark

`setMark(handle: 36 bytes)`

**Brief.** Sets the sender's mark, or puts another in its place. A mark is the handle of an
image file in the content store; a wallet shows it as the back of the coins of the tokens
the account issues.

**Arguments.** `handle`: the 36 bytes of the file's content id, as `setIcon`'s.

**Details.** Under an icon's rule: the bytes are a content id's, the store has the file
when the mark is set (`ipfs+1`: `fileSize(handle)`, asked in the transaction) and the file
is at most 32 KiB (32,768 stored bytes). What kind of image the bytes are is not known
here. The row is keyed by the sender (`MarkTable`), so nobody sets another account's mark,
and no token is read: an account that issues nothing may have a mark, which nothing shows.
Setting the handle the account has already changes nothing, emits nothing and asks the
store nothing.

**Who may call.** Any account, for itself.
**Emits.** `MarkSet` (the account, the handle), public, where the handle changed.
**Refused when.** "not a content id"; "the mark's file is not in the file store: store it
first"; "a mark's file is at most 32,768 bytes".
**See also.** `removeMark`; the query field `marks`.

Source: `service/src/lib.rs` (`setMark`), `core/src/actions.rs` (`set_mark`); tests
`core/src/tests.rs` (`an_accounts_mark_is_its_own_a_content_id_the_store_has_and_small`),
`service/src/display_tests.rs`
(`an_accounts_mark_and_a_trustees_kind_names_are_their_own`)

#### removeMark

`removeMark()`

**Brief.** Takes the sender's mark away.

**Details.** Removes the sender's row of `MarkTable`. The file is the content store's and is
not touched.
**Who may call.** Any account, for itself.
**Emits.** `MarkRemoved` (the account), public.
**Refused when.** "the account has no mark".

Source: `service/src/lib.rs` (`removeMark`), `core/src/actions.rs` (`remove_mark`); tests
as `setMark`

#### nameKind

`nameKind(kind: u8, name: String)`

**Brief.** The sender's name for a kind of account it keeps: an exchange that keeps
people's tokens in accounts of kind 16 says "Trading balance" once, and a wallet shows that
under the exchange's account name in place of the number.

**Arguments.** `kind`: the kind named, 16 to 255 (the kinds below 16 are the token rule's
own and are named by whoever shows them). `name`: at most 24 bytes, one line of UTF-8;
empty takes the name away.

**Details.** The row is keyed by (sender, kind) (`KindNameTable`): an account names only
the kinds of the accounts it keeps, and the name is across every token. No token is read.
The name is the trustee's word about its own accounts: a view shows it as text beside the
trustee's account name, never as an account. The name the kind has already (and an empty
name for a kind that has none) changes nothing and emits nothing.

**Who may call.** Any account, for the kinds of account it keeps.
**Emits.** `KindNamed` (the trustee, the kind, the name; an empty name: taken away),
public, where the name changed.
**Refused when.** "a trustee names its kinds of account from 16 up"; "kind name longer than
24 bytes"; "not one line of text".
**See also.** The query field `kindNames`; [Address type (`kind`)](#25-address-type-kind).

Source: `service/src/lib.rs` (`nameKind`), `core/src/actions.rs` (`name_kind`); tests
`core/src/tests.rs` (`a_trustee_names_its_own_kinds_of_account_from_sixteen_up`),
`service/src/display_tests.rs`
(`an_accounts_mark_and_a_trustees_kind_names_are_their_own`)

#### setHalves

`setHalves(token_id: u32, a: u32, b: u32)`

**Brief.** The two tokens a token stands for: a pool's share stands for the pool's two
tokens, and a wallet draws its coin from the two.

**Arguments.** `a`, `b`: the two tokens' numbers. `setHalves(token_id, 0, 0)` takes the
halves away: the row is removed and the token stands for none (as an empty name does in
`nameKind`; there is no action of its own for it).

**Details.** Each half is a token that has a record when this is said (a cancelled one
too), is not `token_id`, and is not the other half. The row is the token's own
(`HalvesTable`), which no transfer reads. **It is the issuer's word and nothing here holds
it true**: the service does not know what a share is redeemed for. A half whose record is
swept later is still named in the row; a reader that finds no such token shows that half
plain. The halves the token has already change nothing, log nothing and emit nothing.

**Who may call.** The token's issuer, at any time while the token is live.
**Emits.** `HalvesSet` (the token, `a`, `b`; both 0: taken away), public, where they
changed.
**Log.** A change `halvesSet` (value `a | b << 32`), where they changed.
**Refused when.** "token not found"; "this token is cancelled"; "only the token's owner may
do this"; "the halves are two other tokens that exist".
**See also.** The query field `tokensDisplay`; `HalvesTable`.

Source: `service/src/lib.rs` (`setHalves`), `core/src/actions.rs` (`set_halves`); tests
`core/src/tests.rs`
(`a_tokens_halves_are_two_other_tokens_that_exist_named_by_its_issuer`),
`service/src/display_tests.rs`
(`a_tokens_halves_are_two_other_tokens_and_no_transfer_touches_the_display_data`)

#### setName

`setName(token_id: u32, name: TokenName)`

**Brief.** The issuer names its token, once.

**Arguments.**

| Argument | Meaning |
|---|---|
| `name` | The name, one 64-bit number: the code of a text of at most 18 characters `a`-`z`, `0`-`9` and `-`, a letter first, no two hyphens together (`TokenName`; in JSON, the text). Unique for the issuer |

**Details.** A name is never changed or removed, and never given again: when a cancelled
token's record is swept its name's row stays, so the issuer can give that name to no other
token (a link or another service's record by `issuer.name` never comes to mean another
token). No reader finds a token by the name of a swept one: `getName`, `getNamed` and the
query `tokenByName` answer nothing. The token is called `issuer.name`, and by the name alone where that
is its issuer's account name (the token `psi` of the account `psi` is `psi`); until named,
`issuer.#number`. An issuer groups its tokens with a hyphen inside the name (`btc-main`,
`usd-savings`). Never proxied.

**The number must be a name's exact code.** 0, and a number whose text does not encode
back to it, are refused ("not a token name") and nothing is stored (see [Token](#21-token)).
Whoever sends this action makes the number from text with the coder
(`TokenName::from_exact`), which gives only exact codes.

**Who may call.** The token's issuer, at any time after creation.
**Emits.** `NameSet` (token, name), public.
**Refused when.** "not a token name" (the number 0, or a number that is no name's code); "token not found"; "this token is
cancelled"; "only the token's owner may do this"; "the token is named already"; "the issuer
has used this name before" (for one of its tokens, also one since cancelled and swept).

Source: `service/src/lib.rs:1294`, `core/src/actions.rs:1659`, `core/src/name.rs:39`;
tests `core/src/tests.rs:1243`, `service/src/tests.rs:3797`

#### getToken

`getToken(token_id: u32) -> optional TokenRow`

**Brief.** A token: its record and its totals. Public.

**Details.** Never proxied: a caller reads here what a token routes to its issuer, and what
its issuer may still do, before touching it. Nothing is answered for a number that is no
token (never created, or cancelled and its record swept). A cancelled token is answered,
with `cancelled` not 0. Changes nothing.

**Returns.** See [TokenRow](#tokenrow).
**Who may call.** Anyone.

Source: `service/src/lib.rs:1338`; test `service/src/tests.rs:839`

#### getBalance

`getBalance(token_id: u32, account: AccountNumber) -> Quantity`

**Brief.** The amount in `account`'s own balance of the token.

**Details.** `getEscrow` for the address `{account, account, 0}`, the amount alone, in the
smallest unit; 0 where the account has no balance row. Proxied like `getEscrow`.

**Who is answered.** `account` itself; a sub-account of `account`; the issuer of a token
whose issuer sees all. Anybody else: "not authorized".

Source: `service/src/lib.rs:1364`, `core/src/actions.rs:1795`; test
`service/src/tests.rs:839`

#### getEscrow

`getEscrow(token_id: u32, address: Address) -> Escrow`

**Brief.** What is at an address: the row (amount, terms, orders, and whether a row is
stored there at all).

**Details.** Meant for a contract that checks, inside its transaction, what it set up. The
name says escrow, but it answers any address, an own balance included. An address with no
row answers `{0, 0, 0, false}`, which is different from an escrow kept at zero
(`exists: true`). The unissued and retired addresses answer the token's own numbers.
Changes nothing. A cancelled token is still answered. For a token that does not exist, a
party of the address is told that nothing is there.

**Who is answered.**

| Asker | Answered |
|---|---|
| The address's trustee | Yes |
| A sub-account of the trustee (`trustee+N`) | Yes |
| The address's beneficiary | Yes |
| The issuer of a token whose issuer sees all | Yes, for any address |
| Anybody else, a beneficiary's sub-account included | "not authorized" |

**Proxied** where `proxies & 8`: the issuer's `onRead(token_id, asker, address)` answers
with the same shape, the row as *its* books have it, or lets this service answer.

**Refused when.** "not an address"; "not authorized".
**See also.** `getBalance`, `baseGetEscrow`, `readAs`, [Escrow](#escrow).

Source: `service/src/lib.rs:1388`, `core/src/actions.rs:1795`, `core/src/ledger.rs:271`;
tests `core/src/proxies.rs:1854`, `core/src/proxies.rs:1967`,
`service/src/issuer_tests.rs:2051`

#### readAs

`readAs(token_id: u32, asker: AccountNumber, address: Address) -> Escrow`

**Brief.** `getEscrow`, asked on behalf of `asker` by this service's own query service.

**Details.** The query service has already established who is asking. It asks through this
action so that a query about a token whose reads are proxied is answered by its issuer like
any other read. The read rule of `getEscrow` is applied to `asker`, not to the sender.

**Who may call.** `tokens+1` and nobody else.
**Refused when.** "not authorized" (another sender, or `asker` may not read the address);
"not an address".

Source: `service/src/lib.rs:1403`, `service/src/lib.rs:249`

#### getOffer

`getOffer(token_id: u32, account: AccountNumber, kind: Kind) -> optional Terms`

**Brief.** The terms `account` offers, as a trustee, for escrows of `kind` in this token; or
nothing. Public.

**Details.** The answer is the terms byte a new escrow `{account, anyone, kind}` opens with
(see [Terms](#213-terms)). A depositor reads it, shows it to the user, and states it as `terms`
in its transfer. Changes nothing; never proxied.
**Who may call.** Anyone.

Source: `service/src/lib.rs:1419`; test `service/src/tests.rs:839`

#### getName

`getName(token_id: u32) -> optional IssuerName`

**Brief.** The name a token's issuer gave it, with the issuer; or nothing. Public.

**Details.** Nothing: no such token, or its issuer has not named it. The answer is an
[IssuerName](#issuername): `{ issuer: AccountNumber, name: TokenName }`, 16 bytes. A name
that is no text's code is answered as it is stored; the reader's `TokenName::text` then
gives nothing and the token is shown as unnamed. Changes nothing; never proxied.
**Who may call.** Anyone.
**See also.** `psibase::services::tokens::label_of(token_id, issuer)`, which makes this call
and gives what the token is called.

Source: `service/src/lib.rs:1308`; test `service/src/tests.rs:3797`

#### getNamed

`getNamed(issuer: AccountNumber, name: TokenName) -> optional u32`

**Brief.** The number of the token `issuer` gave this name to; or nothing. Public.

**Details.** Nothing is also the answer for the number 0, which is no name. Changes
nothing; never proxied.
**Who may call.** Anyone.

Source: `service/src/lib.rs:1322`; test `service/src/tests.rs:3797`

#### canReceive

`canReceive(token_id: u32, from: Address, to: Address) -> u8`

**Brief.** What a transfer of the token from `from` to `to` would do on arriving: 0 fail, 1
land, 2 wait. Public.

**Details.** The second half of the transfer rule and nothing of the first: it says nothing
of whether the funds may leave `from`. It is answered as if the trustee of `from` sent the
transfer, with flags 0 and terms 0. It changes nothing and never aborts. It is the built-in
rule's answer: a token that proxies transfers is not asked, so for such a token the answer
may differ from what the issuer's service then does.

0 is also the answer for an address that is not well formed, for `from` equal to `to`, for a
`to` of kind 1 or 2, and for a token that does not exist or is cancelled.

**Who may call.** Anyone.

Source: `service/src/lib.rs:1436`, `core/src/actions.rs:914`; tests
`core/src/rules.rs:4075`, `service/src/tests.rs:1076`

#### The issuer's handlers (what a proxied action calls)

These are not actions of `tokens`. They are the actions a token's **issuer service**
implements, on the issuer's account, for the groups its token proxies. Tokens calls them.
Every handler must check that its caller is the account `tokens`: anybody can call an
action.

| Handler | Asked by | Returns |
|---|---|---|
| `onTransfer(token_id, sender, from, to, amount, memo, data, flags, terms)` | `transfer`, `burn` | `false` continue, `true` handled |
| `onAccept(token_id, account)` | `accept` | `false` continue, `true` handled |
| `onSetOrder(token_id, sender, address, on, terms)` | `setOrder` | `false` continue, `true` handled |
| `onSetOffer(token_id, sender, kind, terms)` | `setOffer` | `false` continue, `true` handled |
| `onRead(token_id, asker, address)` | `getBalance`, `getEscrow`, `readAs` | none: continue; an `Escrow`: the answer |

The arguments are those of the action that asks, with the original sender added. A handler
may abort, which refuses the action with the handler's words. While it is asked, the
issuer's service may call the base actions and `issuerEvent`; calling the proxied action
itself asks it again, down to the node's limit on nested calls. After "continue", the
built-in rule starts again from its first read, so it judges the state as the handler left
it. An issuer account with no service cannot be called: the proxied action then fails.

Source: `rust/psibase/src/services/tokens.rs:1147`, `service/src/chain.rs:375`,
`core/src/actions.rs:442`; tests `core/src/proxies.rs:226`, `core/src/proxies.rs:308`,
`core/src/proxies.rs:658`, `core/src/proxies.rs:1198`

### 4.2 UI events of the service (signals)

**What a UI event is.** Every change the service makes is told by one event, emitted in the
action that made the change. Each event names its **readers**: everybody ("public"), or a
list of accounts. The node streams an event to the open connections of its readers and
keeps nothing of it. A page that holds the answer of a query applies the events of each
later block, in the order emitted, and then shows what the query would answer now; it never
has to ask again.

Most views do not read these events themselves: the wallet's client plugin applies them and
tells its views in its own, simpler events (see the client plugin's events). This section
is for whoever writes such a plugin, or a service's own page.

**Rules that hold for every event.**

- An event carries the amount moved or the new value of a setting. It never carries a
  balance.
- An event is emitted only where something changed (the entries say where an action emits
  always).
- Events of one action are emitted in the order listed in that action's "Emits". Events of
  one block reach a reader in the order emitted (`README.md`, "The live view").
- Accounts are 64-bit account numbers; an address is trustee, beneficiary, kind and a
  64-bit tag (0 for none); amounts are whole numbers of the smallest unit.
- Each event has a **number**, fixed for good, by which a subscription selects it.
- **No event is stored.** The service emits no history event. What is kept of a movement
  and of a change to a token is its entry in the [history log](#the-history-log), a row of
  the service written in the same action; the last column says which entry.
- The events are still packed by hand (`core/src/events.rs`, `data` and `from_data`). A
  declared, bounded form of them (a `tokens-events` crate) is planned and not built in this
  step (see [Planned changes](#75-planned-changes)).

| No. | Event | Readers | Log entry written beside it |
|---|---|---|---|
| 0 | `TokenCreated` | Everybody | Change `created` |
| 1 | `TokenFlagsSet` | Everybody | Change `settings`, `historyOn` or `historyOff` |
| 2 | `Transferred` | The accounts of both addresses | The transfer, under the event's `seq` |
| 3 | `Supply` | Everybody | |
| 4 | `IconSet` | Everybody | Change `iconSet` |
| 5 | `IconRemoved` | Everybody | Change `iconRemoved` |
| 6 | `OfferSet` | Everybody | |
| 7 | `StateSet` | The account | |
| 8 | `HolderSet` | The account and the issuer | |
| 9 | `OrdersSet` | The accounts of the address | |
| 10 | `Accepted` | The account (and an issuer that sees all) | |
| 11 | `ProxiesSet` | Everybody | Change `proxies` (not at creation) |
| 12 | `Cancelled` | Everybody | Change `cancelled` |
| 13 | `Swept` | The accounts of the address | `Swept`, where the row held funds |
| 14 | `TokenRemoved` | Everybody | Change `removed` |
| 15 | `NameSet` | Everybody | Change `named` |
| 16 | `DayClosed` | Everybody | (a row of `DayTable`, not a log entry) |
| 17 | `Described` | Everybody | Change `described` |
| 18 | `MarkSet` | Everybody | |
| 19 | `MarkRemoved` | Everybody | |
| 20 | `KindNamed` | Everybody | |
| 21 | `HalvesSet` | Everybody | Change `halvesSet` |

The numbers are 0 to 21 with none left out (`events::EVENT_COUNT` is 22); a test holds each
event to its number (`the_events_are_numbered_0_to_one_less_than_their_count_with_none_left_out`).
When the symbol's event (`SymbolSet`, 8) went with the symbol service, the events after it
each moved down by one.

Source: `core/src/events.rs` (`Event`, `index`), `core/src/actions.rs` (`change`, the log
entries), `service/src/chain.rs` (`emit`, the emit site)

#### TokenCreated

A token was created.

**Emitted by.** `create`, `createWith`, `createNamed`, always, first of the action's events.
**Readers.** Everybody.

| Field | Meaning |
|---|---|
| `token` | The new token's number |
| `precision` | Its decimal places, 0 to 8 |
| `max_issued` | The most that may ever be issued, in the smallest unit |
| `issuer` | The account that created it: its issuer, for good |
| `flags` | The settings byte it starts with (see Token settings) |

**What a UI should do.** A page that lists tokens adds this one with nothing issued. The
token's `may_proxy` is not in this event: where it is not 0, `ProxiesSet` follows at once.

Source: `core/src/events.rs:28`, `core/src/actions.rs:739`

#### TokenFlagsSet

The token's settings changed: its issuer gave a right up.

**Emitted by.** `setTokenConf`, where the settings changed.
**Readers.** Everybody.

| Field | Meaning |
|---|---|
| `token` | The number of the token whose settings changed |
| `flags` | The **whole** settings byte from now on, not the bit that changed |

**What a UI should do.** Replace the settings it holds for the token; show what the issuer
may still do.

Source: `core/src/events.rs:43`, `core/src/actions.rs:1622`

#### Transferred

Funds moved from one address to another: the one event of every movement.

**Emitted by.** `transfer`, `mint`, `burn`, `baseTransfer` (always, once per call that
moved funds), and `issuerEvent` (with `flags` 128; nothing moved in this service).
**Readers.** The accounts of the two addresses (`from`, and `to` as given in the event). For
a token whose issuer sees all, and for every `issuerEvent`, the issuer too.

| Field | Meaning |
|---|---|
| `token` | The token that moved |
| `seq` | The transfer's number (`Seq`, 8 bytes, right after `token` in the packed event): the key of its log entry, larger than that of every transfer before it. Where the transfer waits it is also the tag of `to` |
| `from` | The address the funds left. Kind 2: a mint. Kind 1: a waiting transfer was taken |
| `from_terms` | The terms of the row at `from` where it is an escrow; 0 for an own balance and for unissued |
| `to` | **Where the funds are now.** Kind 1: the transfer waits, and this is its temporary escrow. Kind 3: a burn |
| `to_terms` | The terms of the row at `to` where it is an escrow (for a row this transfer opened: the terms it opened with); 0 for an own balance and for retired |
| `amount` | How much moved, in the smallest unit |
| `flags` | The transfer's flags as sent (1 prove, 2 wait); or 128 alone: the issuer's own account of a movement |
| `memo` | The sender's text for people; may be empty |
| `data` | The sender's bytes for programs; may be empty |
| `by` | The account whose act it was: a party of `from`, or the token's issuer acting by its right |

**What a UI should do.**

- Subtract `amount` from the row at `from` and add it to the row at `to`, for the rows it
  holds. A row it did not hold and now needs can be started from `to_terms` and `amount`
  where the page's list reaches that key.
- A `to` of kind 1 whose beneficiary is the reader is a payment waiting for the reader:
  offer "accept" and "send back". A `to` of kind 1 whose trustee is the reader is a payment
  the reader sent that waits: offer "take back".
- A `from` of kind 1 ends that waiting payment: remove it. Its address is the same as the
  `to` of the event that sent it, and its tag is that event's `seq`, which is how the two
  are linked.
- `seq` only grows: a reader that keeps the largest `seq` it applied can tell an event it
  has already applied from a new one.
- `by` different from both parties of `from` means the issuer took the funds.
- With `flags` 128, add an entry to history and change no amount.

**Ordering.** Where the action also emits `DayClosed`, that comes first; `Supply`, where
emitted, comes after.

Source: `core/src/events.rs:66`, `core/src/actions.rs:1184`, `core/src/actions.rs:1752`;
tests `core/src/rules.rs:2541`, `core/src/tests.rs:415`

#### Supply

The token's two supply totals are these now.

**Emitted by.** `mint`, `burn`, and any `transfer` or `baseTransfer` out of unissued or into
retired (after `Transferred`); `sweep`, where rows that held funds were removed and the
token's record stays.
**Readers.** Everybody.

| Field | Meaning |
|---|---|
| `token` | The number of the token whose supply totals these are |
| `issued` | Everything ever minted, less what sweeping removed: the new total |
| `retired` | Everything ever burned: the new total |

**What a UI should do.** Replace both numbers. In circulation: `issued - retired`.

Source: `core/src/events.rs:104`, `core/src/actions.rs:674`

#### IconSet

The token's icon is this file now: its first icon, or another in place of the one it had.

**Emitted by.** `setIcon`, where the handle changed (setting the handle the token has
already emits nothing). **Readers.** Everybody.

| Field | Meaning |
|---|---|
| `token` | The number of the token that got the icon |
| `handle` | The handle of the image file in the content store: the 36 bytes of its content id |

**What a UI should do.** Ask for the image through the page's own host, at
`/proxy/ipfs/ipfs/<the handle as text>` (the content id's text, 59 characters): the node
refuses a page that asks another app's host, a picture included. The address changes with
the image, so a cached copy is never stale. Where the store does
not have the file, show no icon.

Source: `core/src/events.rs:116`, `core/src/actions.rs:1641`; test
`core/src/tests.rs:177`

#### IconRemoved

The token has no icon now.

**Emitted by.** `removeIcon`, always. (Sweeping a cancelled token's record removes its icon
too, and says `TokenRemoved`, not this.) **Readers.** Everybody.
**Fields.** `token`: the token.
**What a UI should do.** Show the token without an icon.

Source: `core/src/events.rs:124`, `core/src/actions.rs:1650`

#### OfferSet

What a trustee offers for one kind of escrow in a token changed.

**Emitted by.** `setOffer`, `baseSetOffer`, where the offer changed; `sweep`, per offer
removed (with no terms).
**Readers.** Everybody.

| Field | Meaning |
|---|---|
| `trustee` | The account that offers to keep funds for others |
| `token` | The number of the token the offer is in |
| `kind` | The address type the offer is for: 0, or 16 to 255 |
| `terms` | The terms an escrow of that kind opens with from now on; none: the offer is withdrawn |

**What a UI should do.** A deposit page that shows this trustee's terms shows the new ones;
with none, a deposit that would have to open the escrow is no longer possible.

Source: `core/src/events.rs:126`, `core/src/actions.rs:1384`

#### StateSet

What happens to others' deposits into the account's own balance changed.

**Emitted by.** `setState`, where the state changed. **Readers.** The account alone.

| Field | Meaning |
|---|---|
| `account` | The account whose balance it is |
| `token` | The number of the token the setting is for (an account has one setting per token) |
| `state` | 0 ask (they wait), 1 accept (they land), 2 reject (refused) |

**What a UI should do.** Show the new setting. Nothing that the account holds or that
already waits is changed by it.

Source: `core/src/events.rs:139`, `core/src/actions.rs:1340`; test
`core/src/tests.rs:505`

#### HolderSet

What the token's issuer recorded for an account, in advance of its accepting the token,
changed.

**Emitted by.** `allowHolder` (with 1), `denyHolder` (with 2) and `forgetHolder` (with 0),
where the record changed; `sweep`, per record removed.
**Readers.** The account and the issuer. (From a sweep after the token's record is gone:
the account alone, and `issuer` is 0.)

| Field | Meaning |
|---|---|
| `token` | The number of the token whose issuer made the record |
| `account` | The account the record is about |
| `issuer` | The token's issuer; 0 where the token's record is gone |
| `holder` | The record from now on: 0 nothing, 1 approved, 2 rejected |

**What a UI should do.** For the account: with 2, say that the issuer has rejected it for
this token and that accepting will fail. For the issuer: update its list of approvals.

Source: `core/src/events.rs:152`, `core/src/actions.rs:1305`

#### OrdersSet

The orders of the row at an address changed: a standing order was set or cleared, or the
issuer froze or unfroze it.

**Emitted by.** `setOrder`, `baseSetOrder`, `freeze`, where the orders changed. A `setOrder`
that opens an empty escrow emits it too.
**Readers.** The accounts of the address.

| Field | Meaning |
|---|---|
| `token` | The number of the token the address is in |
| `addr` | The address whose row changed, or was opened empty by this act |
| `terms` | The row's terms; 0 for an own balance |
| `orders` | The row's **whole** orders byte from now on: 1 the trustee's standing order, 2 the beneficiary's, 4 frozen |

**What a UI should do.** Replace the row's orders. A row the page does not hold may have
been opened by this very act: start it from `terms`, with amount 0. With bit 4, show the
address as frozen and offer no movement from it or into it.

Source: `core/src/events.rs:174`, `core/src/actions.rs:1517`, `core/src/actions.rs:1575`

#### Accepted

An account accepted a token: it agreed to its issuer's terms and holds a balance of it from
now on.

**Emitted by.** `accept`, once per account and token (nothing where the balance already
existed, nor where the issuer's service "handled" the acceptance); `create`, `createWith`,
`createNamed` for the issuer.
**Readers.** The account; and the token's issuer where the token lets its issuer see all.
A UI event only: it is streamed and not stored (there is no history of acceptances; that an
account has accepted a token is its own-balance row, and for an issuer that sees all the
list `holders`).

| Field | Meaning |
|---|---|
| `token` | The number of the token that was accepted |
| `account` | The account that accepted |
| `issuer` | The token's issuer where the event is also for it (a token whose issuer sees all, or the issuer's own acceptance by creating the token); else 0 |

**What a UI should do.** Add an own-balance row for the account: amount 0, arrival setting
"ask". Payments that wait for the account can now be claimed.

Source: `core/src/events.rs:185`, `core/src/actions.rs:1264`; test
`core/src/rules.rs:781`

#### ProxiesSet

The groups of actions the token routes to its issuer's service, and those it may still come
to route, changed.

**Emitted by.** `setProxies`, `giveUpProxy`, where a value changed; `createWith` and
`createNamed`, where `may_proxy` is not 0.
**Readers.** Everybody.

| Field | Meaning |
|---|---|
| `token` | The number of the token whose proxy bytes changed |
| `proxies` | The whole byte asked now: 1 transfer and burn, 2 accept, 4 set-up, 8 read |
| `may_proxy` | The groups that may still come to be asked; 0: never again |

**What a UI should do.** Replace both. Of a token with any bit in `may_proxy`, say that it is
run by its issuer's contract.

Source: `core/src/events.rs:202`, `core/src/actions.rs:1715`

#### Cancelled

The token's issuance is cancelled, for good.

**Emitted by.** `cancel`, always. **Readers.** Everybody.

| Field | Meaning |
|---|---|
| `token` | The number of the token whose issuance is cancelled |
| `deadline` | Seconds since 1970: until then only the issuer sweeps, from then anyone |

**What a UI should do.** Show the token's rows as cancelled, with no action but "remove"
(for the issuer at once, for others after the deadline).

Source: `core/src/events.rs:212`, `core/src/actions.rs:1855`

#### Swept

The row at an address of a cancelled token was removed, with whatever it held.

**Emitted by.** `sweep`, per row removed. **Readers.** The accounts of the address.

| Field | Meaning |
|---|---|
| `token` | The number of the cancelled token the row was of |
| `addr` | The address whose row is gone |

**What a UI should do.** Remove the row, and what it held from any sum it shows.

Source: `core/src/events.rs:221`, `core/src/actions.rs:1911`

#### TokenRemoved

The record of a cancelled token was removed: there is no such token any more.

**Emitted by.** `sweep` with `record`. **Readers.** Everybody.
**Fields.** `token`: the number that is no token now, and never will be again.
**What a UI should do.** Drop the token and everything of it.

Source: `core/src/events.rs:230`, `core/src/actions.rs:1963`

#### NameSet

The token's issuer named it: its name from now on, for good.

**Emitted by.** `setName`, `createNamed`, always. **Readers.** Everybody.

| Field | Meaning |
|---|---|
| `token` | The number of the token that was named |
| `name` | The name, a `TokenName`: the 64-bit code of its text (8 bytes in the event) |

**What a UI should do.** Call the token by its label from now on: the name alone where its
text is the issuer's account name, else `issuer.name` (the issuer is known from the token).
A name whose number is no text's code leaves the token called `issuer.#number`.

Source: `core/src/events.rs:233`, `core/src/actions.rs:1670`, `core/src/name.rs:72`

#### DayClosed

The token's public totals as they stood at the close of a day on which it moved.

**Emitted by.** `transfer`, `mint`, `burn`, `baseTransfer`: by the first movement of a
later day that counts toward the totals or changes the supply, before its `Transferred`.
**Readers.** Everybody.

| Field | Meaning |
|---|---|
| `token` | The number of the token whose totals these are |
| `day` | The day that closed, in days since 1 January 1970 |
| `transfers` | Movements that changed the funds' beneficiary, up to that close |
| `volume` | The sum of their amounts, in the smallest unit (128 bits) |
| `moves` | Movements that kept the beneficiary and changed the trustee |
| `moved` | The sum of their amounts (128 bits) |
| `holders` | Accounts whose own balance was not zero, as the record had it when this event was made |
| `issued`, `retired` | The token's supply totals at that close |

All figures are cumulative: one day's own figures are the difference from the event before.
The day that is not over has no event; its totals are in the token's record. The same
figures are written to one row of `DayTable`, which the query `tokenDays` reads.

**What a UI should do.** A chart of the token's days appends one point. The live wallet does
not need it.

Source: `core/src/events.rs:248`, `core/src/actions.rs:630`, `core/src/stats.rs:102`;
test `core/src/tests.rs:1374`

#### Described

A token's issuer changed what it says of the token: its display name, its description or
the words on its coin's rim.

**Emitted by.** `describe`, where the words changed. **Readers.** Everybody.
**Fields.** `token`: the token. The words are not in the event.

**What a UI should do.** A view that shows the token's words asks for them again
(`tokensDisplay`); a view that does not, does nothing. This is the one event of the display
data that carries no new value: every follower of the service's public events is sent it,
and it is kept to the token's number so that an issuer cannot push text to all of them.

Source: `core/src/events.rs` (`Described`), `core/src/actions.rs` (`describe`)

#### MarkSet

An account's mark is this file now: its first mark, or another in place of the one it had.

**Emitted by.** `setMark`, where the handle changed. **Readers.** Everybody.

| Field | Meaning |
|---|---|
| `issuer` | The account whose mark it is |
| `handle` | The handle of the image file in the content store: the 36 bytes of its content id |

**What a UI should do.** A view that shows the back of the coins of that account's tokens
replaces the mark it holds; it checks the image as it checks an icon.

Source: `core/src/events.rs` (`MarkSet`), `core/src/actions.rs` (`set_mark`)

#### MarkRemoved

The account has no mark now.

**Emitted by.** `removeMark`, always. **Readers.** Everybody.
**Fields.** `issuer`: the account.
**What a UI should do.** Show the backs of that account's coins without a mark.

Source: `core/src/events.rs` (`MarkRemoved`), `core/src/actions.rs` (`remove_mark`)

#### KindNamed

A trustee named a kind of account it keeps, or took the name away.

**Emitted by.** `nameKind`, where the name changed. **Readers.** Everybody.

| Field | Meaning |
|---|---|
| `trustee` | The account that keeps accounts of this kind |
| `kind` | The kind named: 16 to 255 |
| `name` | The name: at most 24 bytes, one line. Empty: the kind has no name now |

**What a UI should do.** Replace the name it holds for (trustee, kind), or drop it where
the name is empty. The name is shown as text beside the trustee's account name.

Source: `core/src/events.rs` (`KindNamed`), `core/src/actions.rs` (`name_kind`)

#### HalvesSet

A token's issuer said which two tokens the token stands for, or that it stands for none.

**Emitted by.** `setHalves`, where the halves changed. **Readers.** Everybody.

| Field | Meaning |
|---|---|
| `token` | The token that stands for the two |
| `a`, `b` | The two tokens' numbers. Both 0: the token stands for none now |

**What a UI should do.** Replace the halves it holds for the token. A half that is no token
(swept since) is shown plain.

Source: `core/src/events.rs` (`HalvesSet`), `core/src/actions.rs` (`set_halves`)

### 4.3 Queries (the query service's schema)

The token service answers questions about what it stores through a second service, its
*query service*. The query service is the Rust crate `r-tokens`
(`packages/user/Tokens/query-service`), installed on the sub-account `tokens+1`. It stores
nothing of its own: every answer is read from the tables of `tokens`, the
[history log](#the-history-log) among them. No answer is read from the `events` service:
the token service stores no history event.

**Where a query is sent.** The query service answers HTTP requests made to the host of the
token service, `tokens.<network>` (for example `tokens.psibase.localhost`). It serves one
GraphQL schema, in one form:

| Request | What it is |
|---|---|
| `POST /pql` | A compiled query. The answer is bytes (PSSZ) |
| `GET /pql-schema` | The schema that queries are compiled against, as bytes |

*pql* is a GraphQL query in binary form. A client takes the query text, compiles it against
the schema the service publishes at `/pql-schema`, and posts the compiled query to `/pql`.
The service parses no query text. The answer is the PSSZ encoding of what the query
selects; the client reads it as typed values or turns it back into the JSON a GraphQL
client expects (`rust/psibase/src/serve_http.rs:293`).

The query service has no `/graphql` path of its own. A tool that posts query *text* to
`https://tokens.<network>/graphql` is still answered: the node's own HTTP service compiles
the text and asks `/pql` for it. The data, the names and the refusals are the same through
both doors (test `a_query_sent_as_pql_is_answered_as_the_same_query_sent_as_text`,
`packages/user/Tokens/service/src/tests.rs:2050`). A `GET /graphql` answers the schema as
text (`tests.rs:2291`). The examples below are written as query text.

**Every value with a meaning has a named type**, the same in an answer and in an argument:
a token's number is a `TokenId`, an amount an `Amount`, an account an `AccountNumber`, a
tag a `Tag`, and so on. No amount, account, token number, tag or time is a bare `String`
or `Int` (test `the_schemas_values_have_named_types_and_their_text_forms`,
`tests.rs:5471`). Each named type has a *text form*, which a query written as text is
answered in and writes its arguments in, and a *binary form*, which a query sent as pql is
answered in. Both are listed under [Scalars](#scalars-query-type).

**Every field that reads one thing by its key has a list form** that reads up to 100 by
their keys, in the order asked: `tokens` (of `token`), `addresses` (of `address`),
`tokensStats` (of `tokenStats`), `tokensByName` (of `tokenByName`), `holderStates` (of
`holder`), `transfers` (of `transfer`). An entry is null where there is nothing of that key.
The display data has list forms only, of at most 64 keys each: `tokensDisplay`, `marks`,
`kindNames`. **What the single form
refuses, the list form refuses whole**: one entry the asker may not read refuses the whole
field, in the single form's words. An entry is never answered null because it may not be
read (test `the_list_forms_answer_in_the_order_asked_and_refuse_what_the_single_form_refuses`,
`tests.rs:5204`).

**Who is asking.** Many fields take an argument `user`. The *user* is the account whose
data is asked for, and it has to be the account that is asking. The service decides who is
asking once for each request (`serveSys`, `packages/user/Tokens/query-service/src/lib.rs:1314`):

- The asker is the account of the *session* the request came with: the sign-in of that
  account at the host `tokens.<network>`.
- A request with no session has no asker.
- A request made on another account's host that reuses this server has no asker, whatever
  session it came with.
- A request that came through another app's host (the node's
  `https://<app>/proxy/tokens/...`, which the node marks with the header `X-Psibase-Via`)
  has no asker. It is the app's page that asks, not the user. An app reads a user's wallet
  through the token service's plugin, which asks the user first.

A request with no asker is answered what anybody is answered: the public fields (`token`,
`tokens`, `tokenByName`, `tokensByName`, `tokenStats`, `tokensStats`, `tokenDays`, `offer`,
`headBlock`, `tokensDisplay`, `marks`, `kindNames`, `billingService`). Every field that takes `user` refuses it, in these words (`lib.rs:396`):

> permission denied: '<user>' must authorize your app to make this query. Send it through
> `tokens:plugin/authorized::graphql`.

The same words refuse a signed-in account that names another account as `user`.

**A refusal is a field's error.** A field that refuses is null in the answer, and its
refusal is in `errors`, with the words quoted on this page. Other fields of the same query
are still answered (`lib.rs:388`). One case is not this: a refusal made by another
service that the field called (see `address` for a token whose reads its issuer answers).

**Amounts.** Every amount is a whole number of the token's smallest unit, the scalar
`Amount`. Its text form is its decimal digits in a string (`"12345"`), always, because a
JSON number cannot hold a 64-bit integer; in pql it is 8 bytes. The token's `precision`
says how many of those digits are decimal places: `"12345"` of a token with precision 2 is
shown as 123.45. No field returns an amount as decimal text with a point.

**Accounts.** An account is the scalar `AccountNumber`: its name as text (`"alice"`), its
64-bit number in pql.

**Tags.** A tag is the scalar `Tag`: one 64-bit number, 0 for none. Its text form is its
decimal digits in a string (`"0"`, `"17293822569102704647"`); never hex, never a name. In
pql it is 8 bytes. In an argument written as text it is written the same way (`tag: "0"`).

**Numbers of transfers.** A log entry's number is the scalar `Seq`: one 64-bit number,
unique and larger for a later entry, whose high 32 bits are the time of its block in
seconds. Its text form is its decimal digits in a string (every number is above 2^53); in
pql it is 8 bytes. It is the id of a transfer (`transfer`, `transfers`), the order of
history and the cursor of `history` and `tokenHistory`.

**Lists and paging.** Every list is a *connection*: it is read a page at a time, and a
page says whether there is more. There are two kinds of list, with slightly different
rules.

| | Lists of rows | Lists of log entries |
|---|---|---|
| Fields | `mine`, `heldByMe`, `issuedTokens`, `holders` | `history`, `tokenHistory` |
| Order | The list's key | The entries' numbers: the order things happened |
| Cursor | The row's key, as text | The entry's number, typed (`Seq`) |
| No `first`, no `last` | The first 100 | The newest 50 |
| Largest page | 100 | 100 |
| Edges of a page | In the list's order, whichever end was read | In the order read: newest first for `last`, oldest first for `first` |

Common to both:

- `first: n` asks for the first `n` entries after the cursor `after` (or from the start).
- `last: n` asks for the last `n` entries before the cursor `before` (or from the end).
- Giving both `first` and `last` is refused: "give `first` or `last`, not both".
- A size above 100 is taken as 100. A size below 0 is taken as 0.
- A cursor leaves its own entry out of the page.
- No list has a count and no row has a total: a count would be a read of the whole list.
  `pageInfo.hasNextPage` (or `hasPreviousPage`) says that there is more.
- A list has one order. Nothing can be sorted or filtered by anything else.

A *cursor* of a list of rows is the row's key in that list, as text, so a page asked for
again later starts where it started before, whatever was added or removed in between. The
cursors:

| List | Cursor | Example |
|---|---|---|
| `mine` | `token/trustee/kind/tag` | `7/alice/16/0` |
| `heldByMe` | `token/beneficiary/kind/tag` | `7/bob/1/17293822569102704647` |
| `issuedTokens` | The token's number | `7` |
| `holders` | The account's name | `alice` |

In a row's cursor the token, the kind and the tag are decimal numbers and the account is
its name. A tag is always there: no tag is `0`, and there is no other "none". A cursor
that is not a key of the list is refused: "not a cursor of this list" (a tag with a sign,
a space or a leading zero, an account not written as the chain writes it, a missing or an
extra part). The key need not be of a row that still exists
(`packages/user/Tokens/query-service/src/pages.rs:147`, `pages.rs:166`).

For a list of rows, "more" on the side the page was read toward is exact; on the other
side it is true exactly when a cursor was given on that side (`pages.rs:92`).

For a list of log entries, a cursor is a `Seq`: text that is not a number does not compile
into a query and is refused. `hasNextPage` is told only for a page asked with `first`
(newer entries exist beyond it), and `hasPreviousPage` only for a page asked with `last`
or with neither (older entries exist); the other one is `false` whatever the list holds.
`pageInfo.endCursor` is the number of the last entry the service READ, kept in the page or
left out by a filter: give it as the next `before` (or `after`).

**Limits.**

- A page has at most 100 entries, and each list form takes at most 100 keys
  (`MAX_IDS`, `lib.rs:43`).
- The three fields of the display data take at most 64 keys each (`MAX_DISPLAY`).
  `kindNames` answers up to 240 names for each trustee asked (the kinds 16 to 255), so one
  answer holds at most 15,360 names of at most 24 bytes each (368,640 bytes of names).
- `history` and `tokenHistory` take no filter: a page is one range of an index and costs
  exactly its rows. A view that shows less (one address's movements, the Activity without
  the billing service's use of the account's fuel) leaves the rest out of the pages it
  reads, and may show fewer rows than a page has.
- One call of `transfersIn` reads at most 512 entries of the party's list
  (`SCAN_BUDGET`, `lib.rs`) while it leaves out the entries that are no transfers, so its
  page may be short with `more` true.
- The pql door applies the default limits of the query engine to each query (query size
  and response size; `rust/psibase/src/serve_http.rs:308`). Their values: not established
  (see *Not established*).

**One block.** A request is answered from the chain as it is at the head block when the
request is served. All fields of one query are read at that one block, so a page asks for
everything it needs to be consistent in one query. `headBlock` returns that block's
number (`lib.rs:337`, `lib.rs:1024`).

#### Root fields

##### mine (query)

`mine(user: AccountNumber!, tokenId: TokenId, trustee: AccountNumber, first: Int, last: Int,
before: String, after: String): AddressRowConnection`

The rows `user` is the beneficiary of.

This is one of the two lists that make up an account's wallet. It holds every address
whose beneficiary is `user`: the account's own balances, what other accounts hold for it,
and the transfers that wait for it to take them.

| Argument | Meaning |
|---|---|
| `user` | The account whose rows these are. It has to be the asker |
| `tokenId` | Absent: every token. Given: that token's rows only |
| `trustee` | Absent: every trustee. Given: only what that trustee holds |
| `first`, `after` | A page read forward |
| `last`, `before` | A page read from the end |

`trustee` needs `tokenId`. With `trustee` equal to `user`, the answer is the account's own
balance of that token and its own pockets (addresses it holds for itself under a kind and
a tag).

**Answered:** `user` itself. **Refused:**

- anybody else, and a request with no asker: "permission denied: '<user>' must authorize
  your app to make this query. Send it through `tokens:plugin/authorized::graphql`."
- `trustee` without `tokenId`: "`trustee` needs `tokenId`"
- both `first` and `last`: "give `first` or `last`, not both"
- a bad cursor: "not a cursor of this list"

**Order and paging:** by token, then trustee, then kind, then tag. A cursor is
`token/trustee/kind/tag`, for example `7/alice/16/0` (the tag in decimal digits, 0 for
none). With neither `first` nor `last`: the first 100 rows.

**Rows:** see [AddressRow](#addressrow-query-type). An account with no rows gets an empty page. A
token whose reads are routed to its issuer keeps its balances in its issuer's books; this
list has only the rows the token service itself stores. Ask `address` for one address of
such a token.

See also: `heldByMe`, `address`, `addresses`, `history`.

Source: `packages/user/Tokens/query-service/src/lib.rs:491`; test
`packages/user/Tokens/service/src/tests.rs:1571`

##### heldByMe (query)

`heldByMe(user: AccountNumber!, tokenId: TokenId, first: Int, last: Int, before: String,
after: String): AddressRowConnection`

The rows `user` is the trustee of for somebody else.

This is the second list of an account's wallet. It holds every address whose trustee is
`user` and whose beneficiary is another account: what the account holds for others, and
the transfers it sent that still wait for their receiver. The account's own balances are
not in it (they are in `mine`).

| Argument | Meaning |
|---|---|
| `user` | The trustee. It has to be the asker |
| `tokenId` | Absent: every token. Given: that token's rows only |
| `first`, `after` | A page read forward |
| `last`, `before` | A page read from the end |

**Answered:** `user` itself. **Refused:** as `mine` (anybody else; both `first` and
`last`; a bad cursor), in the same words.

**Order and paging:** by token, then beneficiary, then kind, then tag. A cursor is
`token/beneficiary/kind/tag`, the tag in decimal digits, 0 for none. With neither `first`
nor `last`: the first 100 rows.

**Rows:** see [AddressRow](#addressrow-query-type). The list is read from an index the token service
writes only for queries (`ByTrusteeTable`); no action reads it.

See also: `mine`, the action `heldBy` (the same list, for a trustee's own services).

Source: `packages/user/Tokens/query-service/src/lib.rs:551`; test
`packages/user/Tokens/service/src/tests.rs:1571`

##### address (query)

`address(tokenId: TokenId!, trustee: AccountNumber!, beneficiary: AccountNumber!, kind: Kind!,
tag: Tag!): AddressRow`

What is at one address of a token.

An address is `{trustee, beneficiary, kind, tag}`: what `trustee` holds for `beneficiary`
under a kind and a tag. An account's own balance is the address with that account as
both, kind 0 and tag 0.

| Argument | Meaning |
|---|---|
| `tokenId` | The number of the token the address is read in |
| `trustee` | The account that holds the funds |
| `beneficiary` | The account they are held for |
| `kind` | 0 none; 1 a transfer that waits; 2 unissued; 3 retired; 16 and up: the trustee's own |
| `tag` | The tag, 0 for none. In a query written as text: its digits in a string, `tag: "0"` |

All five are required. The unissued address and the retired address (the token's issuer as
both accounts, no tag) are answered with the token's own numbers: what may still be
issued, and what was destroyed (`tests.rs:1841`).

**Answered:** the address's trustee; its beneficiary; and the issuer of a token that was
created to let its issuer see all (the token setting 16). The issuer of any other token
is answered only where it is a party of the address. **Refused:**

- everybody else, and a request with no asker: "permission denied: an address is read by
  its trustee and its beneficiary, and by the issuer of a token created to let its issuer
  see all"
- a tag with kind 0: "not an address"
- a `tag` or a `kind` that is not a value of its type (a tag written as hex or as a name,
  a kind above 255): the query does not compile, and is refused before anything is read

**Result:** one [AddressRow](#addressrow-query-type), or null where nothing is stored at the
address. Null is not a refusal, and it is not the same as a row kept at amount `"0"`.

**A token whose reads its issuer answers** (`Token.proxies` has bit 8): the field asks the
token service (its action `readAs`, made for the asker), which asks the issuer's service.
The issuer's service answers with the row as its own books have it, or lets the built-in
rule answer. A refusal is then in the words of the service that refused; the built-in
rule's words are "not authorized" (test
`a_token_whose_books_are_its_issuers_answers_the_same_calls`,
`packages/user/Tokens/service/src/issuer_tests.rs:544`).

**Cost:** two reads by key: the token's record, then the row (for a token with proxied reads,
the call to the token service instead of the row).

See also: `addresses` (up to 100 at once), `mine`, `heldByMe`, the token service's action
`getEscrow` (the same rule, for services).

Source: `packages/user/Tokens/query-service/src/lib.rs:624`, `lib.rs:408` (the rule)

##### addresses (query)

`addresses(tokenId: TokenId!, keys: [Address!]!): [AddressRow]`

What is at up to 100 addresses of one token: the list form of `address`.

| Argument | Meaning |
|---|---|
| `tokenId` | The number of the token the addresses are read in |
| `keys` | The addresses, each an [Address](#address-query-type). At most 100 |

In a query written as text a key is the object `{trustee: "exchange", beneficiary: "alice",
kind: 16, tag: "0"}`; in a query sent as pql it is the address's 25 bytes. For addresses of
several tokens, ask this field once for each token, under aliases.

**Result:** one entry for each key, in the order asked. An entry is an
[AddressRow](#addressrow-query-type), or null where nothing is stored at that address. An
address given twice is answered twice. An empty list is answered with an empty list.

**The rule of `address`, for every entry.** Each entry is read for the account that is
asking. One entry that account may not read (it is neither party of it, nor the issuer
that sees all), or that is no address (a tag with kind 0), **refuses the whole field**, in
`address`'s words, and the field is null: nothing of it is answered. An entry is never
null because it may not be read; null says only that nothing is stored there.

**Refused:**

- more than 100 keys: "at most 100 addresses per query" (exactly 100 are answered)
- a tag with kind 0 in any key: "not an address"
- any key the asker may not read, and a request with no asker: "permission denied: an
  address is read by its trustee and its beneficiary, and by the issuer of a token created
  to let its issuer see all"

For a token that routes reads to its issuer each entry is one call to the token service's
`readAs`, and a refusal is in the words of the service that refused.

**Cost:** one read by key for each entry, after one read of the token's record for each.

See also: `address`.

Source: `packages/user/Tokens/query-service/src/lib.rs:662`; test
`packages/user/Tokens/service/src/tests.rs:5204`

##### offer (query)

`offer(tokenId: TokenId!, account: AccountNumber!, kind: Kind!): Terms`

The terms a trustee offers for a kind of escrow in a token.

A trustee can offer a kind of escrow: "anyone may open an escrow of this kind, in this
token, with me as its trustee, on these terms" (the token service's `setOffer`). This
field reads one such offer.

| Argument | Meaning |
|---|---|
| `tokenId` | The number of the token the offer is in |
| `account` | The trustee that offers |
| `kind` | The kind of escrow asked about |

**Answered:** anybody. An offer is made to everybody. Never refused.

**Result:** the offer's terms, the scalar `Terms` (a number), the same bits as
`AddressRow.terms`: 1 the trustee may withdraw, 2 the beneficiary may withdraw, 4 somebody
other than the two may deposit, 32 the row stays when it is empty, 64 funds leave only as
the whole amount. Null where the account offers nothing for that kind in that token.

**Cost:** one read by key.

There is no list form of this field.

See also: the token service's actions `setOffer` and `getOffer`.

Source: `packages/user/Tokens/query-service/src/lib.rs:687`

##### token (query)

`token(tokenId: TokenId!): Token`

A token's public details, by its number.

**Answered:** anybody, signed in or not. Never refused.

**Result:** one [Token](#token-query-type), or null where there is no token of that number (never
created, or cancelled and its record removed). A token that is cancelled and not yet
removed is still answered, with `cancelled` not null.

See also: `tokens`, `tokenByName`, `tokenStats`.

Source: `packages/user/Tokens/query-service/src/lib.rs:698`

##### tokens (query)

`tokens(ids: [TokenId!]!): [Token]`

The public details of up to 100 tokens: the list form of `token`.

**Answered:** anybody. **Refused:** more than 100 numbers: "at most 100 tokens per query".

**Result:** one entry for each number in `ids`, in the order asked (a number given twice is
answered twice). An entry is a [Token](#token-query-type), or null where there is no token of
that number. An empty list is answered with an empty list.

See also: `token`.

Source: `packages/user/Tokens/query-service/src/lib.rs:709`; test
`packages/user/Tokens/service/src/tests.rs:5204`

##### tokenStats (query)

`tokenStats(tokenId: TokenId!): TokenStats`

A token's public totals, as of now.

How much a token is used: how many times it changed hands and how much moved, how many
times it changed keeper and how much, how many accounts hold some, how much was issued
and retired. These are totals since the token was created, not of one day.

**Answered:** anybody (test with no sign-in,
`a_tokens_totals_are_public_and_count_what_changes_hands_and_what_changes_keeper`,
`tests.rs:4155`). Never refused.

**Result:** one [TokenStats](#tokenstats-query-type), or null where there is no token of that
number. Its `day` is the day of the last movement that was counted (0 before the first).

**Cost:** one read of the token's record and one of its totals.

See also: `tokensStats`, `tokenDays` (the same totals at the close of past days).

Source: `packages/user/Tokens/query-service/src/lib.rs:726`

##### tokensStats (query)

`tokensStats(ids: [TokenId!]!): [TokenStats]`

The public totals of up to 100 tokens: the list form of `tokenStats`.

**Answered:** anybody. **Refused:** more than 100 numbers: "at most 100 tokens per query".

**Result:** one entry for each number in `ids`, in the order asked. An entry is a
[TokenStats](#tokenstats-query-type), or null where there is no token of that number. An empty
list is answered with an empty list.

**Cost:** for each entry, one read of the token's record and one of its totals.

See also: `tokenStats`, `tokens`.

Source: `packages/user/Tokens/query-service/src/lib.rs:734`; test
`packages/user/Tokens/service/src/tests.rs:5204`

##### tokenDays (query)

`tokenDays(tokenId: TokenId!, last: Int): [TokenStats!]!`

A token's totals at the close of each of its last days.

Once for each day on which a token moved, the token service writes the totals as they
stood at the close of that day to one row of its `DayTable` (at the first counted movement
of a later day). This field returns those rows as points. Each point is
cumulative, like `tokenStats`: the figures of one day are the difference between two
consecutive points. The day that is not closed yet has no point; its totals so far are
`tokenStats`.

| Argument | Meaning |
|---|---|
| `tokenId` | The number of the token whose closed days are listed |
| `last` | How many of the newest points to return. Absent: 100. Below 1: 1. Above 100: 100 |

**Answered:** anybody. Never refused.

**Result:** a list of [TokenStats](#tokenstats-query-type), oldest first, at most 100. Each point's
`day` is the day it is the close of. A day on which the token did not move has no point,
and a day older than 18 months may be gone (the rows are kept as long as the history log).
The list is empty (not null) for a token none of whose days is closed yet, and for a
token that does not exist (`tests.rs:4276`).

**Paging:** none. There is no cursor: the list cannot be read further back than its
newest 100 points.

See also: `tokenStats`.

Source: `packages/user/Tokens/query-service/src/lib.rs:755`

##### tokenByName (query)

`tokenByName(issuer: AccountNumber!, name: TokenName!): Token`

The token an issuer gave a name to.

A token's issuer can name it, once (the token service's `setName`). The name is unique for
the issuer; two issuers may each have a token of the same name.

| Argument | Meaning |
|---|---|
| `issuer` | The account that issues the token |
| `name` | The name alone (`"usd-savings"`), not the token's label: the scalar `TokenName`, written as its text, at most 18 characters `a`-`z`, `0`-`9` and `-`, a letter first |

**Answered:** anybody.

**Result:** the [Token](#token-query-type), or null where the issuer has no token of that name.

**Refused:** a `name` that is not the text of a name (capitals, a digit first, two hyphens
together, more than 18 characters) is not a `TokenName`, and the query is refused before
anything is read.

**Cost:** one read by key, and one of the token it names.

To find the token a person typed (`psi`, `mybank.usd-savings`), read the text by the
display rule (one word is issuer and name alike) and ask this field.

See also: `tokensByName`, `Token.label`, `Token.name`.

Source: `packages/user/Tokens/query-service/src/lib.rs:772`; test
`packages/user/Tokens/service/src/tests.rs:3969`

##### tokensByName (query)

`tokensByName(names: [IssuerName!]!): [Token]`

The tokens up to 100 issuers gave these names to: the list form of `tokenByName`.

| Argument | Meaning |
|---|---|
| `names` | The names, each an [IssuerName](#issuername-query-type): an issuer and the name it gave. At most 100 |

In a query written as text a name is the object `{issuer: "mybank", name: "usd-savings"}`;
in a query sent as pql it is its 16 bytes.

**Answered:** anybody. **Refused:** more than 100 names: "at most 100 names per query"; a
`name` that is not the text of a name, as `tokenByName`.

**Result:** one entry for each of `names`, in the order asked. An entry is a
[Token](#token-query-type), or null where the issuer has no token of that name. An empty list
is answered with an empty list.

**Cost:** for each entry, one read by key and one of the token it names.

See also: `tokenByName`.

Source: `packages/user/Tokens/query-service/src/lib.rs:789`; test
`packages/user/Tokens/service/src/tests.rs:5204`

##### issuedTokens (query)

`issuedTokens(user: AccountNumber!, first: Int, last: Int, before: String, after: String):
TokenConnection`

The tokens `user` issues.

A token's *issuer* is the account that created it, for good: no action changes it. This
field lists the tokens an account created.

| Argument | Meaning |
|---|---|
| `user` | The issuer. It has to be the asker |
| `first`, `after` | A page read forward |
| `last`, `before` | A page read from the end |

**Answered:** `user` itself. **Refused:**

- anybody else, and a request with no asker: "permission denied: '<user>' must authorize
  your app to make this query. Send it through `tokens:plugin/authorized::graphql`."
- both `first` and `last`: "give `first` or `last`, not both"
- a bad cursor: "not a cursor of this list"

**Order and paging:** by the token's number. A cursor is that number in decimal digits
(`"7"`). With neither `first` nor `last`: the first 100.

**Result:** each node is a [Token](#token-query-type) as of now. A token whose record is gone
(cancelled and removed) is left out. An account that issues nothing gets an empty page
(`tests.rs:2617`).

**Cost:** read from a list by issuer that is written when a token is created; nothing is
searched.

See also: `holders`, `tokenHistory`.

Source: `packages/user/Tokens/query-service/src/lib.rs:818`

##### holder (query)

`holder(tokenId: TokenId!, account: AccountNumber!): HolderState`

What a token's issuer recorded for an account in advance of its accepting the token.

An issuer that chooses who may hold its token can record, for an account that has not
accepted the token yet, that it is approved or rejected (the token service's `allowHolder`
and `denyHolder`; `forgetHolder` takes the record away). Of the service's rules only
`accept` is decided by the record (the three holder actions and `sweep` read it to know
what to change). This field reads it.

**Result:** the scalar `HolderState`: `none` nothing recorded, `approved`, `rejected` (in
pql: one byte, 0, 1, 2). The field does not say whether the account holds the token, nor
whether it has accepted it (that is its balance row: `mine`, `address`). `none` is also
the answer for a token that takes no such record, and for a token that does not exist
when the account itself asks.

**Answered:** `account` itself, and the token's issuer. **Refused:** anybody else, and a
request with no asker: "permission denied: what an issuer recorded for an account is told
to that account and to the issuer" (`tests.rs:2868`). The field is then null.

See also: `holderStates`, `holders`, the token service's `allowHolder`, `denyHolder`,
`forgetHolder` and `accept`.

Source: `packages/user/Tokens/query-service/src/lib.rs:874`, `lib.rs:444` (the rule)

##### holderStates (query)

`holderStates(tokenId: TokenId!, accounts: [AccountNumber!]!): [HolderState!]`

What a token's issuer recorded for up to 100 accounts: the list form of `holder`.

| Argument | Meaning |
|---|---|
| `tokenId` | The number of the token whose issuer's records are read |
| `accounts` | The accounts asked about. At most 100 |

**Result:** one `HolderState` for each account, in the order asked. Every entry has an
answer (`none` where nothing is recorded): there is no null entry here.

**The rule of `holder`, for every entry.** The token's issuer may ask about any account.
Anybody else may ask only about itself, so a list that names another account **refuses the
whole field**, and the field is null (`tests.rs:5458`).

**Refused:**

- a list that names an account the asker may not ask about, and a request with no asker:
  "permission denied: what an issuer recorded for an account is told to that account and
  to the issuer"
- more than 100 accounts: "at most 100 accounts per query"

**Cost:** one read by key for each account, after one read of the token's record for each.

See also: `holder`.

Source: `packages/user/Tokens/query-service/src/lib.rs:889`; test
`packages/user/Tokens/service/src/tests.rs:5204`

##### holders (query)

`holders(user: AccountNumber!, tokenId: TokenId!, first: Int, after: String):
AddressRowConnection`

The holders of a token, for its issuer.

Only for a token that was created to let its issuer see all (the token setting 16, given
when the token is created or never). For such a token this field lists the accounts that
accepted it, each with its own balance.

| Argument | Meaning |
|---|---|
| `user` | The token's issuer. It has to be the asker |
| `tokenId` | The number of a token whose issuer sees all; its holders are listed |
| `first`, `after` | A page read forward. There is no `last` and no `before` |

**Answered:** the issuer of a token created to let its issuer see all. **Refused:**

- anybody but `user`, and a request with no asker: "permission denied: '<user>' must
  authorize your app to make this query. Send it through
  `tokens:plugin/authorized::graphql`."
- a `user` that is not the token's issuer; a token not created to let its issuer see
  all; a token that does not exist: "permission denied: a token's holders and its whole
  history are read by its issuer, and only where the token was created to let its issuer
  see all"
- a bad cursor: "not a cursor of this list"

**Order and paging:** by account. A cursor is the account's name (`"alice"`). At most 100
a page, also with no `first`.

**Result:** each node is the [AddressRow](#addressrow-query-type) of one account's own balance
(trustee and beneficiary that account, kind 0, no tag). The amount may be `"0"`: an
account that accepted the token stays in the list when its balance is empty. What others
hold for an account is not in this list. The issuer itself is in the list. The list is
read from a display index (`AcceptedTable`) written when an account accepts a token whose
issuer sees all.

See also: `tokenHistory`, `holder`, `address`.

Source: `packages/user/Tokens/query-service/src/lib.rs:925`; test
`packages/user/Tokens/service/src/tests.rs:2557`

##### tokenHistory (query)

`tokenHistory(user: AccountNumber!, tokenId: TokenId!, last: Int, before: Seq):
ActivityConnectionBySeq`

The whole history of a token, for its issuer, from the moment the issuer turned it on.

Only for a token that was created to let its issuer see all, and only while its issuer
keeps a history of it (`setHistory`; the setting 8). Every log entry of the token made
while the history was on: transfers, sweeps and changes, whoever's. Entries made before it
was turned on, or while it was off, are not listed. While it is off the field is refused;
what was listed earlier stays until it expires and is read again when it is turned back
on.

| Argument | Meaning |
|---|---|
| `user` | The token's issuer. It has to be the asker |
| `tokenId` | The number of the token whose history is listed |
| `last` | How many of the newest entries, before `before`. Absent: 50. At most 100 |
| `before` | A cursor (`Seq`): the page ends before that entry |

**Answered:** the issuer of a token created to let its issuer see all, while the token
keeps a history. **Refused:**

- anybody but `user`: the "must authorize your app" words, as for `holders`
- a `user` that is not the issuer; a token not created to let its issuer see all; a
  token that does not exist: "permission denied: a token's holders and its whole history
  are read by its issuer, and only where the token was created to let its issuer see
  all"
- a token whose history is off: "this token keeps no history for its issuer: its issuer
  turns that on with setHistory"

**Order and paging:** newest first. `hasPreviousPage` says older entries exist; `endCursor`
is the `before` of the next page. The log keeps an entry 18 months.

**Result:** each node is an [Activity](#activity-query-type).

See also: `history` (one account's part of it), `holders`, the action `setHistory`.

Source: `packages/user/Tokens/query-service/src/lib.rs` (`tokenHistory`); test
`service/src/history_tests.rs`
(`the_issuer_reads_token_history_only_while_opted_in_and_only_from_then`)

##### headBlock (query)

`headBlock: Int!`

The number of the block this answer was read at.

The answer to a query is read at the head block: every field of one answer, the history
too (the log is a table of the token service, complete as of that block). The field is
kept for now because the wallet's snapshot queries ask for it.

**Answered:** anybody. No arguments. Never refused. `0` where the chain has no head block.

(The name of the result's type in the published schema, for an unsigned 32-bit number:
not established; the tests read it as a number.)

Source: `packages/user/Tokens/query-service/src/lib.rs` (`headBlock`)

##### transfer (query)

`transfer(user: AccountNumber!, seq: Seq!): Transfer`

One transfer by its number, with its memo and its data.

| Argument | Meaning |
|---|---|
| `user` | The account that asks. It has to be the asker |
| `seq` | The transfer's number: what the transfer action returned, the `seq` of its event, or a waiting row's tag |

**Answered:** a party of the transfer (an account of one of its two addresses), and the
issuer of a token created to let its issuer see all. **Null:** no entry has that number;
the entry has expired (the log keeps one 18 months); the number is a token change's or a
sweep's. **Refused:**

- anybody but `user`: the "must authorize your app" words
- a transfer `user` is no party of: "permission denied: a transfer is read by the accounts
  of its two addresses, and by the issuer of a token created to let its issuer see all".
  A number is guessable, so this is a refusal and not a null

**Result:** a [Transfer](#transfer-query-type).

See also: `transfers`, the actions `transfersOf` and `transfersIn`.

Source: `packages/user/Tokens/query-service/src/lib.rs` (`transfer`, `read_transfer`); test
`service/src/history_tests.rs`
(`a_non_party_is_refused_a_transfer_by_its_number_and_a_sees_all_issuer_is_not`)

##### transfers (query)

`transfers(user: AccountNumber!, seqs: [Seq!]!): [Transfer]!`

Up to 100 transfers by their numbers: `transfer` for each, in the order asked.

**The same rule as `transfer`, for every entry.** A number that is no transfer's, or has
expired, is null in place. One number of a transfer `user` is no party of refuses the whole
field, in `transfer`'s words: no partial answer hides a refusal. More than 100 numbers is
refused: "at most 100 transfers per query". An empty list is answered with an empty list.

Source: `packages/user/Tokens/query-service/src/lib.rs` (`transfers`)

##### history (query)

`history(user: AccountNumber!, tokenId: TokenId, last: Int, before: Seq, first: Int,
after: Seq): ActivityConnectionBySeq`

The history of `user`: the entries of the log that name the account.

Every movement of funds is one log entry, with the transfer's memo and data. This field
returns the entries listed for `user`: every transfer in which `user` is the trustee or
the beneficiary of the address the funds left, or of the address they are at (a mint, a
burn, the taking of a waiting transfer and the issuer taking funds are all such
transfers); the sweep of a row of `user`'s that held funds; and the changes of the tokens
`user` issues. (That an account accepted a token is not history: it is the account's
balance row.) The log keeps an entry 18 months.

| Argument | Meaning |
|---|---|
| `user` | The account. It has to be the asker |
| `tokenId` | Absent: every token. Given: that token only (read from the list by account and token) |
| `last`, `before` | The newest entries, before a cursor. With neither `first` nor `last`: the newest 50 |
| `first`, `after` | The oldest entries first, after a cursor |

**No filter.** The field has no argument that names an address, a trustee or a kind: a
page is one range of the account's list (or of its list of one token) and costs exactly
its rows. What a view shows less of, it leaves out of the pages it reads:

| View | What it reads | What it keeps of a page |
|---|---|---|
| A row's Details (one address) | `history(user, tokenId, ...)` | The entries whose `from` or `to` is that address |
| The wallet's Activity (the client plugin's `history` and `activity`) | `history(user, ...)` | Everything: what the billing service did with the user's fuel is a row as any other. Which account bills is asked in the same query (`billingService`), and a movement of fuel is worded by it; where it names none, no row is fuel |
| The older plugin's `history` (`plugin`, `queries.history`): the history without fuel use | `history(user, ...)` | Everything but what the billing service did by itself with the user's fuel: a movement out of `{the service that bills, user, 31}` that did not go to the user's own balance, and one into it out of the billing service's own balance. Which account bills is asked in the same query (`billingService`); where it names none, nothing is left out |
| The first fuel | `history(user, tokenId, first: 100)` | The first entry into `{the asking app, user, 31}`; the wallet answers the app of the service that bills, and no other |

Such a view can show fewer rows than the page has, or none, and goes on from `endCursor`.
(The two entries of a transfer that waited need no reading by address: the entry that
ended it has the one that sent it as `waited`, and a waiting row has it as
`AddressRow.transfer`.)

**Answered:** `user` itself. **Refused:**

- anybody else, and a request with no asker: "permission denied: '<user>' must authorize
  your app to make this query. Send it through `tokens:plugin/authorized::graphql`."
- both `first` and `last`: "give `first` or `last`, not both"
- an argument the field does not have (`address`, `withoutTrustee`, `withoutKind`): the
  query does not compile
- a cursor that is not a value of its type (text that is no number, hex, a name, a sign,
  a leading zero): the query does not compile, and is refused before anything is read

**Order and paging:** edges are in the order read: newest first for `last` (and with
neither), oldest first for `first`. At most 100 a page. A cursor is the entry's number
(`Seq`). `hasPreviousPage` is told for `last`, `hasNextPage` for `first`. `endCursor` is
the number of the last entry of the page.

**Result:** each node is an [Activity](#activity-query-type).

See also: `transfer`, `tokenHistory`, the actions `transfersOf` and `transfersIn`.

Source: `packages/user/Tokens/query-service/src/lib.rs` (`history`, `page_of`,
`activity_connection`, `SCAN_BUDGET`); tests `service/src/history_tests.rs`
(`history_of_one_token_is_only_that_token_and_pages_by_number_newest_first`,
`history_takes_no_filter`)

##### tokensDisplay (query)

`tokensDisplay(ids: [TokenId!]!): [TokenDisplay]`

What the issuers of up to 64 tokens say of them, for a wallet to show beside each token's
unique name: the three texts of `describe` and the two halves of `setHalves`.

**Answered:** anybody. **Refused:** more than 64 numbers: "at most 64 tokens per query".

**Result:** one entry for each number in `ids`, in the order asked (a number given twice is
answered twice). An entry is a [TokenDisplay](#tokendisplay-query-type), or null where the
token's issuer said nothing of it (no words and no halves) and where there is no token of
that number. An empty list is answered with an empty list. **Nothing in the answer is
unique or is a token's identity**: a reader shows it as text beside `Token.label`.

**Not members of `Token`.** A reader that holds a token's details keeps every member of
`Token` current by folding the service's events. `Described` does not carry the words, so
they are read here, and asked for again when `Described` names the token; `HalvesSet`
carries the halves.

**Cost:** two reads by key for each entry.

Source: `packages/user/Tokens/query-service/src/lib.rs` (`tokensDisplay`); test
`service/src/display_tests.rs`
(`a_tokens_words_are_its_issuers_three_lines_each_within_its_bound`)

##### marks (query)

`marks(issuers: [AccountNumber!]!): [ContentId]`

The marks of up to 64 accounts (`setMark`).

**Answered:** anybody. **Refused:** more than 64 accounts: "at most 64 issuers per query".

**Result:** one entry for each account in `issuers`, in the order asked: the handle of its
mark's image as a `ContentId` (the content id's text in a query sent as text, its 36 bytes
in one sent as pql), or null where the account has no mark. What kind of image the file is,
and whether the store still has it, is not known here. A reader that holds the answer is
kept current by `MarkSet` and `MarkRemoved`.

**Cost:** one read by key for each entry.

Source: `packages/user/Tokens/query-service/src/lib.rs` (`marks`); test
`service/src/display_tests.rs`
(`an_accounts_mark_and_a_trustees_kind_names_are_their_own`)

##### kindNames (query)

`kindNames(trustees: [AccountNumber!]!): [NamedKind!]`

What up to 64 trustees call the kinds of account they keep (`nameKind`).

**Answered:** anybody. **Refused:** more than 64 accounts: "at most 64 trustees per
query".

**Result:** the names of the first trustee asked, by kind, then the second's, and so on;
each entry is a [NamedKind](#namedkind-query-type) and says whose it is. A trustee that
named none has no entry; one given twice is answered twice. A reader that holds the answer
is kept current by `KindNamed`.

**Cost:** one walk of each trustee's names, which are at most 240: an answer holds at most
15,360 names of at most 24 bytes each (368,640 bytes of names).

Source: `packages/user/Tokens/query-service/src/lib.rs` (`kindNames`),
`service/src/chain.rs` (`kind_names`); test `service/src/display_tests.rs`
(`an_accounts_mark_and_a_trustees_kind_names_are_their_own`)

##### billingService (query)

`billingService: AccountNumber`

Which service bills on this chain: the account `transact` names as its billing service.

**Answered:** anybody. It takes no argument.

**Result:** the account, or null where `transact` names none (a chain that does not bill).
The query service asks `transact` when the field is asked (its action `getBillingService`,
which answers the null account for none). It reads no table of `transact`'s and keeps no
copy of the setting, so one place decides it. Only the account `transact` changes the
setting (`setBillingService`).

**What the wallet takes from it.** The wallet names no account as the billing service.
Which escrow is an account's *fuel* is the one this account holds for it under its fuel
kind (31): the wallet words that row, tells its movements apart in a history, and answers
`refuel` and `first_fuel` to this account's app alone. Every query of the wallet's that
brings rows to be worded asks this field beside them, so the rows and the account are of
one block.

**No event says that the setting changed.** A reader that holds the answer holds it as of
the block it was read at (`headBlock`, asked beside it) until it reads again.

**Cost:** one call of `transact`, which reads one row.

Source: `packages/user/Tokens/query-service/src/lib.rs` (`billingService`, `named`);
tests `packages/user/Tokens/query-service/src/lib.rs`
(`the_null_account_is_nobody_and_any_other_account_is_the_service_that_bills`),
`service/src/tests.rs`
(`the_query_side_answers_that_nobody_bills_where_transact_names_no_service`,
`the_query_side_answers_the_account_transact_names_and_follows_a_change`)

#### Actions of the query service

Besides HTTP requests, the query service has three actions that another service can call.
All are for an account's *own services*: a service that holds funds for others (an
exchange, an escrow service) has a query service of its own on its sub-account
(`trustee+1`), which must be able to list what its parent holds and to read the memos
and data of its transfers. Only an account creates its own sub-accounts, so a caller
whose base account is the account asked about asks as that account.

| Action | Reads | Callable |
|---|---|---|
| `heldBy` | The display index of what a trustee holds (written for queries) | While a query is being served; not in a transaction |
| `transfersOf` | Log entries by their numbers | The token service's main state: the source's comment says while a query is served or in a transaction (no test calls it from a transaction) |
| `transfersIn` | A range of a party's log entries, newest first | The same |

**Who may call `heldBy`:** the account `trustee` itself, or one of its sub-accounts. A
`trustee` that is itself a sub-account is refused whoever asks. Everybody else is
refused, and the action aborts with:

> permission denied: what a trustee holds, and its transfers, are read by the trustee and
> its own sub-accounts

**Who may call `transfersOf` and `transfersIn`:** the account `party` itself, or one of its
sub-accounts, by the same rule. Everybody else is refused, and the action aborts with:

> permission denied: a party's transfers are read by the party and its own sub-accounts

##### heldBy (query service)

`heldBy(trustee: AccountNumber, after: Option<HeldKey>, limit: u32) -> HeldPage`

What a trustee holds for others, a page at a time.

The rows of the addresses `trustee` is the trustee of for somebody else: the same list
that the root field `heldByMe` answers to the trustee's own session.

| Argument | Meaning |
|---|---|
| `trustee` | The account whose list is read |
| `after` | Nothing for the start; or the key of the last row of the page before |
| `limit` | The most rows wanted. Above 100 it is 100. 0 gives no rows |

**Order:** token, then beneficiary, then kind, then tag. The page starts with the row
after `after`; the key need not be of a row that still exists.

**Result:** a `HeldPage`.

| Member | Meaning |
|---|---|
| `rows` | At most `limit` rows, in the list's order |
| `more` | `true` where the list has rows after these |

Each row is a `HeldRow`:

| Member | Type | Meaning |
|---|---|---|
| `token_id` | u32 | The token's number |
| `beneficiary` | `AccountNumber` | The account the funds are held for. Never the trustee itself |
| `kind` | `Kind` | 0 none; 1 a transfer the trustee sent that still waits; 16 and up: the trustee's own |
| `tag` | `Tag` | The address's tag; 0 for none |
| `amount` | u64 | A whole number of the token's smallest unit (a plain number here, not an `Amount`) |
| `terms` | `Terms` | The row's terms: the bits of `AddressRow.terms` |
| `orders` | `Orders` | The row's orders: the bits of `AddressRow.orders` |

A `HeldKey` has the four parts of the key: `token_id` (u32), `beneficiary`
(`AccountNumber`), `kind` (`Kind`), `tag` (`Tag`, 0 for none).

**Refusals** (the action aborts): the words above. A tag is a number, so there is no
refusal for a badly written one.

A token whose reads are routed to its issuer keeps its balances with its issuer and has
no rows here. Ask the token service's `getEscrow` for one address of it.

Source: `packages/user/Tokens/query-service/src/lib.rs:1199`, `lib.rs:171` (`HeldRow`),
`lib.rs:211` (`HeldKey`)

##### transfersOf (query service)

`transfersOf(party: AccountNumber, seqs: Vec<Seq>) -> Vec<Option<TransferRecord>>`

A party's transfers by their numbers.

The transfers with these numbers that `party` is a party of (an account of one of the two
addresses), each with its memo and its data, in the order asked. A service that moves
funds keeps the numbers its transfers returned (`tokens.transfer` returns one) and reads
them back here.

| Argument | Meaning |
|---|---|
| `party` | The account whose transfers are asked. The caller must be it or a sub-account of it |
| `seqs` | The numbers, at most 100 |

**Result:** one entry for each number, in the order asked. `None` in place for a number
that is no transfer's, has expired (the log keeps an entry 18 months), or is a transfer
`party` is no party of. (Unlike the query `transfers`, a number that is not the party's is
answered `None`, not refused.)

Each transfer is a `TransferRecord`:

| Member | Type | Meaning |
|---|---|---|
| `seq` | `Seq` | The transfer's number. Its high 32 bits are the time of its block in seconds (`Seq::seconds`); there is no block number |
| `token_id` | u32 | The token that moved |
| `from` | `Address` | The address the funds left, whole: trustee, beneficiary, kind, tag |
| `to` | `Address` | The address the funds are at after the movement (the temporary escrow, where the transfer waits), whole |
| `amount` | u64 | What moved, in the token's smallest unit |
| `flags` | `TransferFlags` | The transfer's flags (128: the issuer's own account of a movement) |
| `by` | `AccountNumber` | The account whose act it was |
| `memo` | String | The memo; at most 80 bytes |
| `data` | bytes | The pjson the transfer carried; at most 256 bytes |

**Refusals** (the action aborts): the words above; more than 100 numbers: "at most 100
transfers per query".

Source: `packages/user/Tokens/query-service/src/lib.rs` (`transfersOf`, `TransferRecord`)

##### transfersIn (query service)

`transfersIn(party: AccountNumber, token_id: Option<u32>, counterparty:
Option<AccountNumber>, before: Seq, limit: u32) -> TransferPage`

A range of a party's own transfers, newest first.

The transfers `party` is a party of whose numbers are before `before`, descending by
number, read backwards from the party's own list in the history log, which reaches back 18
months. A service keeps no list of its transfers' numbers. A number's high half is its
block's time in seconds, so "before a time" is `before = seconds << 32`.

| Argument | Meaning |
|---|---|
| `party` | The account whose transfers are read. The caller must be it or a sub-account of it |
| `token_id` | Absent: every token. Given: that token only (its own index: no scan) |
| `counterparty` | Only the transfers on the chain of `party` and this account (see below) |
| `before` | Only transfers with a smaller number. `Seq::NONE` (0) for the newest |
| `limit` | The most transfers wanted. Above 100 it is 100 |

**Result:** a `TransferPage`.

| Member | Meaning |
|---|---|
| `transfers` | The transfers, newest first, at most `limit`, each a `TransferRecord` with both full addresses (`from` and `to`, with kind and tag), its memo and its data |
| `last` | The number of the last entry READ, answered or left out: the `before` of the next call. 0 where nothing was read |
| `more` | `true` where the party has entries before `last` |

**With a counterparty: the pair's chain.** The answer is read from the head row of the
pair (`party`, `counterparty`) and then record by record, each naming the one before it:
one point read for the head and one for each record walked, newest first; nothing is
scanned. ONLY TRANSFERS THAT TOUCHED A LINKED ROW ARE ON A CHAIN: a row whose terms have
bit 8 (`Terms::LINKS`) and whose trustee is one of the two accounts, the other being any
other account of that transfer. A transfer between two own balances is on none; nor is a
transfer of a row that was opened without the bit. One chain serves both accounts of the
pair. A pair with no chain is answered an empty page (`last` 0, `more` false): nothing is
refused, since there is no switch to be off. `before` leaves out the records with that
number or a larger one. With `token_id` too, the chain's records of other tokens are
walked and left out, at most 512 records a call, so a page may be short with `more` true
(`last` is the last record walked). A chain ends where its older records have expired
(the log keeps an entry 18 months; a pair's head row goes with its last record). There is
no filter by an address's kind or tag.

**Cost.** Without a counterparty a page is one range of the party's list, or of its list of
one token; with one, 1 read of the head row and 1 for each record (101 for a page of 100). The
party's list also holds entries that are no transfers (changes of tokens it issues,
sweeps): they are read and left out, at most 512 entries a call (`SCAN_BUDGET`), so a page
may be short with `more` true; the next call goes on from `last`.

**Refusals** (the action aborts): the caller is not `party` or one of its sub-accounts
("permission denied: a party's transfers are read by the party and its own sub-accounts").

Source: `packages/user/Tokens/query-service/src/lib.rs` (`transfersIn`, `page_of`,
`TransferPage`, `NO_COUNTERPARTY_INDEX`)

##### HTTP routes (query service)

The action `serveSys` answers the HTTP requests made to `tokens.<network>`. Only the
`http-server` service may call it ("permission denied: only 'http-server' may call
serveSys").

| Request | Answer |
|---|---|
| `POST /pql` | The answer to a compiled query, as bytes |
| `GET /pql-schema` | The published schema, as bytes |
| Any other path | A file of the wallet's pages, or no answer |

`/pql-schema` changes only when the service's code changes. Its reply carries an `ETag`
that is the hash of that code, and `/pql-schema?v=<that hash>` may be kept by a browser
without asking again (`rust/psibase/src/serve_http.rs:275`).

A token's icon is no file of this host. The query answers its content id (`Token.icon`),
and the image is at the content store's own door by id,
`https://ipfs.<network>/ipfs/<content id text>` (`lib.rs:57`), which a page reaches through
its own host: `/proxy/ipfs/ipfs/<content id text>`.

Every other path is looked up in the folder `site` of the app's files (the wallet's
pages). The query service serves no `/graphql` and no GraphiQL page (`tests.rs:2316`);
query text posted to `/graphql` is compiled by the node and sent to `/pql`, as the
introduction says.

Source: `packages/user/Tokens/query-service/src/lib.rs:1314`

#### Types of the query schema

Member names are those of the schema (camelCase). Every member with a meaning has a named
scalar as its type; the scalars and their two forms are under
[Scalars](#scalars-query-type). `Int` is left for page sizes and plain counts.

##### AddressRow (query type)

The row of one address, as its trustee and its beneficiary read it: an own balance, an
escrow, or a transfer that waits. There are no totals: a reader sums the rows it has
read.

| Member | Type | Meaning |
|---|---|---|
| `tokenId` | `TokenId!` | The number of the token the amount is of |
| `trustee` | `AccountNumber!` | The account that holds the funds |
| `beneficiary` | `AccountNumber!` | The account the funds are held for. The same as `trustee` for an own balance and for an account's own pockets |
| `kind` | `Kind!` | The address's kind (a number). See the first table below |
| `kindName` | `KindName` | The kind's name where it is one of the four the token service owns: `"none"`, `"waiting"`, `"unissued"`, `"retired"`. Null for a trustee's own kind (16 to 255), whose meaning is the trustee's to say: what the trustee calls it, if it said, is read with `kindNames` |
| `tag` | `Tag!` | The tag, 0 for none. Tells apart addresses of the same accounts and kind. For a transfer that waits, the token service makes it: it is the number of the transfer that sent it. An address of kind 0 has none |
| `amount` | `Amount!` | What is at the address, in the smallest unit. `"0"` for a row kept while empty |
| `terms` | `Terms!` | What the address is (a number): bits, second table below |
| `orders` | `Orders!` | What changes during the row's life (a number): bits, third table below |
| `token` | `Token` | The token's [Token](#token-query-type), read for each row that asks for it. Null only where the token's record is gone |
| `transfer` | `Transfer` | For a row of kind 1 (waiting): the [Transfer](#transfer-query-type) that waits here, with its sender's memo and data: the log entry whose number is the row's tag. Null for a row of any other kind (whose tag is its trustee's own choice and names no transfer, whatever number it is), and where the entry has expired (the log keeps an entry 18 months; the row and its funds stay). Whoever may read the row may read this |

| `kind` | Address |
|---|---|
| 0 | No kind. With trustee and beneficiary the same and no tag: an own balance |
| 1 | The temporary escrow of a transfer that waits. Trustee: the sender. It has a tag |
| 2 | Unissued: what may still be issued. Only from `address`; not a stored row |
| 3 | Retired: what was destroyed. Only from `address`; not a stored row |
| 16 to 255 | Whatever its trustee means by it |

| `terms` bit | Set means |
|---|---|
| 1 | The trustee may withdraw |
| 2 | The beneficiary may withdraw |
| 4 | Somebody other than the two may deposit. On an own balance: deposits land ("accept") |
| 8 | The trustee links the row's transfers by counterparty (`transfersIn`) |
| 16 | Own balance only: a deposit by anybody else is refused ("reject") |
| 32 | The row stays when it is empty |
| 64 | All or nothing: funds leave only as the whole amount |

An own balance has bits 1 and 2. With neither 4 nor 16 it *asks*: what is sent to it
waits. A transfer that waits has the terms 67 (1 + 2 + 64). Terms are fixed when the row
opens, except bits 4 and 16 of an own balance, which its account sets (`tests.rs:1722`).

| `orders` bit | Set means |
|---|---|
| 1 | The trustee's standing order: every transfer out of the address emits a merkle event |
| 2 | The beneficiary's standing order, likewise |
| 4 | Frozen by the token's issuer: nothing arrives, nothing leaves, but for the issuer |

Source: `packages/user/Tokens/query-service/src/types.rs:156`

##### AddressRowConnection, AddressRowEdge (query type)

A page of `AddressRow`.

| Member | Meaning |
|---|---|
| `edges` | The page's entries, in the list's order. Each: `node` (the row) and `cursor` |
| `nodes` | The same rows without their cursors |
| `pageInfo` | See [PageInfo](#pageinfo-query-type) |

The `cursor` of an edge is the row's key in the list it came from: `token/trustee/kind/tag`
from `mine` (`7/alice/16/0`), `token/beneficiary/kind/tag` from `heldByMe`, the account's
name from `holders`. The tag is in decimal digits, 0 for none.

##### Address (query type)

One address, as the argument `keys` of `addresses` takes it: the token service's own
`Address`, a scalar of the schema.

| Part | Type | Meaning |
|---|---|---|
| `trustee` | `AccountNumber` | The account that holds the funds |
| `beneficiary` | `AccountNumber` | The account they are held for |
| `kind` | `Kind` | The address's kind |
| `tag` | `Tag` | The tag, 0 for none |

In a query written as text: the object `{trustee: "exchange", beneficiary: "alice", kind:
16, tag: "0"}`. In a query sent as pql: its 25 bytes (trustee 8, beneficiary 8, kind 1,
tag 8).

Source: `rust/psibase/src/services/tokens.rs:55`; test
`packages/user/Tokens/service/src/tests.rs:5204`

##### IssuerName (query type)

One issuer's name of a token, as the argument `names` of `tokensByName` takes it: the
token service's own `IssuerName`, a scalar of the schema.

| Part | Type | Meaning |
|---|---|---|
| `issuer` | `AccountNumber` | The account that issues the token |
| `name` | `TokenName` | The name it gave the token |

In a query written as text: the object `{issuer: "mybank", name: "usd-savings"}`. In a
query sent as pql: its 16 bytes (the issuer's number, then the name's).

Source: `packages/user/Tokens/query-service/src/lib.rs:789`; test
`packages/user/Tokens/service/src/tests.rs:5204`

##### Token (query type)

A token's public details.

| Member | Type | Meaning |
|---|---|---|
| `id` | `TokenId!` | The token's number. Never changed, never used again |
| `precision` | `Precision!` | Decimal places an amount is shown with, 0 to 8 |
| `flags` | `TokenSettings!` | The token's settings (a number): bits, table below |
| `proxies` | `Proxies!` | The groups of actions the token routes to its issuer's service now (a number): bits, below |
| `mayProxy` | `Proxies!` | The groups it may still come to route. Same bits. It only loses bits |
| `cancelled` | `DateTime` | Null while the token is live; or the issuance is cancelled, and this is a time (see below) |
| `issuer` | `AccountNumber!` | The account that created the token, for good |
| `issued` | `Amount!` | What has been issued so far, what was later retired included |
| `retired` | `Amount!` | What was destroyed: the amount at the retired address |
| `maxIssued` | `Amount!` | The most that may ever be issued |
| `icon` | `ContentId` | The token's icon: the handle of its image in the content store; null for a token with no icon. See below |
| `name` | `TokenName` | The name its issuer gave it (`"usd-savings"`); null while its issuer has not named it, or named it with a number that is the code of no text |
| `label` | `String!` | What the token is called. See below |

What exists of a token now is `issued` less `retired`. What may still be issued is
`maxIssued` less `issued`.

`cancelled`, when not null, is the time from which anyone may remove what is left of the
cancelled token: the token record's `cancelled` seconds, as a time. In an answer written
as text it is an RFC 3339 time (`"2027-01-31T12:00:00Z"`); in pql it is the whole seconds
since 1 January 1970, 4 bytes, as a block's time is. The Rust type is `psibase::BlockTime`
(`TimePointSec32`). In the published schema
the member is `cancelled: DateTime`, nullable, which a chain test reads from the schema's
text (`tests.rs:5793`).

`label` is what every page shows for the token and what a person types for it, by the one
display rule: the name alone where the name's text is the issuer's account name (`"psi"`
for the token `psi` of the account `psi`); else `issuer.name` (`"mybank.usd-savings"`); and
`issuer.#number` while the issuer has not named the token (`"alice.#7"`). Nothing is
upper-cased (`tests.rs:3969`).

`icon` is the content id's text (59 characters, `b` and then base32 in lower case) in an
answer written as text, and its 36 bytes in an answer sent as pql. A page asks for the image
through its own host, at `/proxy/ipfs/ipfs/<the text>`. The service does not know whether the store
has the file; where it does not, a page shows no icon (`tests.rs:4356`).

`name` likewise is its text in an answer written as text and its 8 bytes in pql.

| `flags` bit | Set means |
|---|---|
| 1 | Unrecallable: the issuer moves funds only as any other party does |
| 2 | Unfreezable: the issuer no longer freezes an address |
| 4 | Uncancellable: the issuer may not cancel the issuance |
| 8 | The issuer keeps a list of every transfer of the token (`tokenHistory`) |
| 16 | The issuer may read every balance and every transfer of the token |

Bits 1, 2 and 4 can be turned on and never off. Bit 8 goes on and off (`setHistory`), only
on a token with bit 16. Bit 16 is given when the token is created or never.

| `proxies` / `mayProxy` bit | Group of actions |
|---|---|
| 1 | Transfer and burn |
| 2 | Accept |
| 4 | Set-up: `setOrder`, `setOffer` |
| 8 | Read: what is at one address |

A token with any of these bits is run by its issuer's contract: the network guarantees
only its interface. A token with `mayProxy` 0 can never be routed to its issuer.

Source: `packages/user/Tokens/query-service/src/types.rs:50`,
`rust/psibase/src/services/token_types/content_id.rs:31`,
`rust/psibase/src/services/token_types/name.rs:33`

##### TokenConnection, TokenEdge (query type)

A page of `Token` (from `issuedTokens`): `edges` (each a `node` and a `cursor`), `nodes`,
`pageInfo`. The cursor is the token's number in decimal digits.

##### PageInfo (query type)

| Member | Meaning |
|---|---|
| `hasPreviousPage` | Whether there are entries before this page |
| `hasNextPage` | Whether there are entries after this page |
| `startCursor` | The cursor of the page's first edge; null for an empty page |
| `endCursor` | The cursor of the page's last edge; null for an empty page |

When each of the first two is exact, and when it is not, depends on the kind of list:
see *Lists and paging* in the introduction. A list of log entries has a page info of its
own type, `PageInfoBySeq`, whose cursors are `Seq`: there `endCursor` is the number of the
last entry the service READ (in the page or left out by a filter), and it is given also
for an empty page that read something.

##### TokenStats (query type)

A token's public totals. Amounts and volumes are in the token's smallest unit.

| Member | Type | Meaning |
|---|---|---|
| `transfers` | `UInt64!` | How many movements made the funds another account's (the beneficiary changed) |
| `volume` | `Volume!` | The sum of the amounts of those movements. It can pass 64 bits |
| `custodyMoves` | `UInt64!` | How many movements kept the beneficiary and changed the trustee |
| `custodyVolume` | `Volume!` | The sum of the amounts of those movements |
| `holders` | `Int!` | The accounts whose own balance of the token is not zero |
| `issued` | `Amount!` | Everything ever minted of the token up to the moment the totals are of |
| `retired` | `Amount!` | Everything ever burned of the token up to that moment |
| `day` | `Day!` | A day, counted in days since 1 January 1970. See below |

`volume` and `custodyVolume` are one 128-bit number each: decimal digits in a string as
text, 16 bytes in pql. The schema's names for the types of the three counts, and their
text forms: not established (the tests read `transfers` and `holders` as numbers or
digits).

`day` from `tokenStats` is the day of the last movement that was counted, 0 before the
first. `day` in a point of `tokenDays` is the day whose close the point is.

What is counted (`packages/user/Tokens/core/src/stats.rs:61`):

- A *transfer* is a movement after which the funds are another account's. A transfer that
  waits is counted once, when it is sent; the receiver taking it is not counted again.
- A *custody move* is a movement after which the funds are still the same account's and
  somebody else keeps them: into an app's keeping, or out of it.
- A movement between two addresses with the same trustee and the same beneficiary is
  counted nowhere. A mint into the issuer's own balance is such a movement.
- What somebody else holds for an account does not make it a holder.

Source: `packages/user/Tokens/query-service/src/types.rs:329`; tests
`packages/user/Tokens/service/src/tests.rs:4155`, `tests.rs:5073`

##### Transfer (query type)

One movement of funds: a transfer's entry in the history log, with the memo and the data
of that transfer. Answered only to a party of it (the accounts of its two addresses) and
to the issuer of a token created to let its issuer see all.

| Member | Type | Meaning |
|---|---|---|
| `seq` | `Seq!` | The transfer's number: its id, its place in history and its cursor. Larger for a later transfer |
| `time` | `DateTime!` | The time of the block it was made in: the number's high half. RFC 3339 text; in pql whole seconds since 1970, 4 bytes |
| `tokenId` | `TokenId!` | The number of the token that moved |
| `token` | `Token` | The token's [Token](#token-query-type). Null only where the token's record is gone |
| `from` | `Address!` | The address the funds left. Kind 2 (unissued): the movement is a mint |
| `to` | `Address!` | The address the funds are at after the movement. Kind 1: the transfer waits there (trustee the sender, beneficiary the receiver, tag this transfer's number). Kind 3 (retired): a burn |
| `amount` | `Amount!` | What moved, in the smallest unit. Never a balance |
| `flags` | `TransferFlags!` | The transfer's flags (a number): bits, table below |
| `by` | `AccountNumber!` | The account whose act it was |
| `memo` | `String!` | The transfer's memo: text for people, at most 80 bytes; `""` for none |
| `data` | `TransferData!` | The transfer's data (at most 256 bytes of pjson): its bytes; empty for none. See below |
| `waited` | `Transfer` | Where `from` is a waiting transfer's address (kind 1): the transfer that made it wait, the entry whose number is `from.tag`, with its sender's memo. Null otherwise, and when that entry has expired |

`from` and `to` are the scalar [Address](#address-query-type): in text the object
`{trustee, beneficiary, kind, tag}`, in pql its 25 bytes.

**The data** is the scalar `TransferData`. In pql: the bytes. In an answer written as
text, as bytes are written in JSON: the node's text door answers the list of the bytes'
numbers (`[10, 31]`; `[]` for none), and psio's interoperable JSON writes their hex digits
(`"0a1f"`). A reader of text takes either (`tests.rs:45`).

How to read `from` and `to`:

| Movement | `from` | `to` |
|---|---|---|
| alice pays bob, and it lands | `{alice, alice, 0}` | `{bob, bob, 0}` |
| alice pays bob, and it waits | `{alice, alice, 0}` | `{alice, bob, 1, its number}` |
| bob takes what waited | `{alice, bob, 1, that number}` | `{bob, bob, 0}` |
| bob deposits with an exchange | `{bob, bob, 0}` | `{exchange, bob, 16}` |
| the issuer mints | `{issuer, issuer, 2}` | `{issuer, issuer, 0}` |

A transfer that waited is two entries. The one that sent it has the temporary escrow as
its `to`. The one that ended it (taken, refused, taken back or passed on) has the same
address as its `from`, and the first as its `waited`. Each has its own memo.

| `flags` bit | Set means |
|---|---|
| 1 | The sender asked for a merkle event for this transfer |
| 2 | The sender asked that it wait for the receiver's acknowledgement |
| 128 | The movement is the issuer's own account of it, not one the token service made |

Bit 128 is only on entries of a token whose transfers are routed to its issuer's service:
the issuer reports a movement in books it keeps (`issuerEvent`), and `by` is the issuer.

`by` is a party of the address the funds left, or the token's issuer acting by its own
right. That is how a holder tells that the issuer took funds from it.

Source: `packages/user/Tokens/query-service/src/types.rs` (`Transfer`)

##### TokenChange (query type)

A change to a token, by its issuer: an entry of the history log.

| Member | Type | Meaning |
|---|---|---|
| `seq` | `Seq!` | The entry's number |
| `time` | `DateTime!` | The time of the block it was made in |
| `tokenId` | `TokenId!` | The token that changed |
| `what` | a number | What changed: 0 created, 1 a setting turned on, 2 what it proxies, 3 cancelled, 4 named, 5 icon set, 6 icon removed, 7 the issuer's history turned on, 8 turned off, 9 the record of the cancelled token removed, 10 described, 11 its halves said |
| `whatName` | `String!` | `what` as a word: `"created"`, `"settings"`, `"proxies"`, `"cancelled"`, `"named"`, `"iconSet"`, `"iconRemoved"`, `"historyOn"`, `"historyOff"`, `"removed"`, `"described"`, `"halvesSet"` |
| `value` | `Amount!` | The change's value: created, `max_issued`; settings, the whole settings byte; proxies, `proxies | may_proxy << 8`; cancelled, the deadline in seconds; named, the name's code; halvesSet, `a | b << 32`; otherwise 0 |
| `by` | `AccountNumber!` | The token's issuer |

Source: `packages/user/Tokens/query-service/src/types.rs` (`TokenChange`),
`core/src/log.rs` (`Change`)

##### Swept (query type)

A row of a cancelled token that held funds was swept: an entry of the history log. The
funds are gone.

| Member | Type | Meaning |
|---|---|---|
| `seq` | `Seq!` | The entry's number |
| `time` | `DateTime!` | The time of the block it was made in |
| `tokenId` | `TokenId!` | The cancelled token |
| `address` | `Address!` | The address whose row was removed |
| `amount` | `Amount!` | What the row held |
| `by` | `AccountNumber!` | The account that swept it |

Source: `packages/user/Tokens/query-service/src/types.rs` (`Swept`)

##### Activity (query type)

One entry of a history (`history`, `tokenHistory`). Exactly one of `transfer`, `change`
and `swept` is not null.

| Member | Type | Meaning |
|---|---|---|
| `seq` | `Seq!` | The entry's number: the list's order and its cursor |
| `transfer` | `Transfer` | The entry, where it is a movement of funds |
| `change` | `TokenChange` | The entry, where it is a change to a token |
| `swept` | `Swept` | The entry, where it is a swept row |

Source: `packages/user/Tokens/query-service/src/types.rs` (`Activity`)

##### ActivityConnectionBySeq, ActivityEdgeBySeq, PageInfoBySeq (query type)

A page of `Activity` (from `history` and `tokenHistory`): `edges` (each a `node` and a
`cursor`), `nodes`, `pageInfo`. The cursor is the entry's number, a `Seq`: the types'
names say which cursor the connection has (`BySeq`), since a connection with a text cursor
is another type.

##### TokenDisplay (query type)

What a token's issuer says of it (`tokensDisplay`). Text beside the token's unique name:
none of it is unique.

| Member | Type | Meaning |
|---|---|---|
| `tokenId` | `TokenId!` | The token this is said of |
| `displayName` | `String!` | What the issuer calls the token: at most 32 bytes, one line. Empty: none |
| `description` | `String!` | What the token is: at most 60 characters, one line. Empty: none |
| `rim` | `String!` | The words on its coin's rim: at most 16 bytes, one line. Empty: none |
| `halves` | `Halves` | The two tokens the token stands for, or null |

Source: `packages/user/Tokens/query-service/src/types.rs` (`TokenDisplay`)

##### Halves (query type)

The two tokens a token stands for (`setHalves`). Each was a token when the issuer said so;
`token` answers null for one whose record was swept since.

| Member | Type | Meaning |
|---|---|---|
| `a` | `TokenId!` | The first half's token |
| `b` | `TokenId!` | The second half's token |

Source: `packages/user/Tokens/query-service/src/types.rs` (`Halves`)

##### NamedKind (query type)

A trustee's name for a kind of account it keeps (`kindNames`).

| Member | Type | Meaning |
|---|---|---|
| `trustee` | `AccountNumber!` | The account that keeps accounts of this kind, and named it |
| `kind` | `Kind!` | The kind named: 16 to 255 |
| `name` | `String!` | The name: 1 to 24 bytes, one line |

Source: `packages/user/Tokens/query-service/src/types.rs` (`NamedKind`)

##### Scalars (query type)

Every value with a meaning has a named scalar, the same in an answer and in an argument.
Each has a *text form* (JSON; a GraphQL query or answer written as text) and a *binary
form* (a query sent as pql is answered in PSSZ).

| Scalar | As text | In pql | Where |
|---|---|---|---|
| `TokenId` | The number (`7`) | 4 bytes | `Token.id`, `AddressRow.tokenId`, `Transfer.tokenId`; every `tokenId` and `ids` argument |
| `AccountNumber` | The account's name (`"alice"`) | 8 bytes, its number | Every account: `user`, `trustee`, `beneficiary`, `issuer`, `by` |
| `Seq` | Decimal digits in a string, always (`"7719839514218201088"`): no sign, no leading zero | 8 bytes | `Transfer.seq`, `Activity.seq`; the `seq` and `seqs` arguments; the cursors and `before`/`after` of `history` and `tokenHistory` |
| `Amount` | Decimal digits in a string, always (`"12345"`, `"0"`): no sign, no leading zero | 8 bytes | `AddressRow.amount`, `Token.issued`/`retired`/`maxIssued`, `TokenStats.issued`/`retired`, the amount of a movement |
| `Volume` | Decimal digits in a string, always (`"2600"`); it can pass 64 bits | 16 bytes | `TokenStats.volume`, `custodyVolume` |
| `Day` | The number (`20804`): days since 1 January 1970 | 4 bytes | `TokenStats.day` |
| `Precision` | The number, 0 to 8 | 1 byte | `Token.precision` |
| `Tag` | Decimal digits in a string, always (`"0"` for none, `"17293822569102704647"`): no sign, no leading zero; never hex, never a name | 8 bytes | `AddressRow.tag`; the `tag` argument of `address`; in an `Address` |
| `Kind` | A number, 0 to 255 | 1 byte | `AddressRow.kind`; the `kind` arguments; in an `Address` |
| `KindName` | `"none"`, `"waiting"`, `"unissued"`, `"retired"` | Its number, 0 to 3 | `AddressRow.kindName` |
| `Terms` | A number (bits) | 1 byte | `AddressRow.terms`, the answer of `offer` |
| `Orders` | A number (bits) | 1 byte | `AddressRow.orders` |
| `TransferFlags` | A number (bits) | 1 byte | `Transfer.flags` |
| `TokenSettings` | A number (bits) | 1 byte | `Token.flags` |
| `Proxies` | A number (bits) | 1 byte | `Token.proxies`, `Token.mayProxy` |
| `HolderState` | `"none"`, `"approved"`, `"rejected"` | 1 byte: 0, 1, 2 | The answers of `holder` and `holderStates` |
| `TransferData` | The bytes as JSON writes bytes: a list of numbers from the node's text door, hex digits in psio's interoperable JSON | The bytes | `Transfer.data` |
| `TokenName` | The name's text (`"usd-savings"`); a text that is no name is refused | 8 bytes | `Token.name`, the argument of `tokenByName`; in an `IssuerName` |
| `ContentId` | The content id's text, 59 characters | 36 bytes | `Token.icon` |
| `Address` | The object `{trustee, beneficiary, kind, tag}` | 25 bytes | The `keys` of `addresses`; `Transfer.from`, `Transfer.to`, `Swept.address` |
| `IssuerName` | The object `{issuer, name}` | 16 bytes | The `names` of `tokensByName` |
| a time (its name begins with `DateTime`) | RFC 3339 text ending in `Z` | Whole seconds since 1970, 4 bytes, for `Token.cancelled` and for a block's time | `Token.cancelled`; `Transfer.time`, `TokenChange.time`, `Swept.time` |

**The text forms of `Amount`, `Volume`, `Tag` and `Seq` are their own**: digits in a string,
always, so that a reader is never given sometimes a number and sometimes a string. A
reader that is given the scalar writes that (psio's client does: an answer sent as pql
and read back gives `"issued": "5000"`, `tests.rs:5626`). A node whose text door does not
know a scalar's text form writes the bare number instead; for a `Volume` above 2^53 that
loses digits. The tests of this package therefore read an amount or a tag from an answer
written as text as either a string of digits or a number (`digits`, `tag_of`,
`tests.rs:34`, `tests.rs:58`). What the node's text door writes for each of them
today: not established here.

In an argument written as text the same forms are written: `tag: "0"`, `kind: 16`,
`tokenId: 7`, `name: "usd-savings"`.

The values and bits of the one-byte scalars are in
[Types of the service](#46-types-of-the-service).

Source: `rust/psibase/src/services/tokens.rs:156` (`Tag`), `tokens.rs` (`Seq`), `tokens.rs:360` (the named bytes),
`tokens.rs:527` (`KindName`), `tokens.rs:1258` (`TokenId`), `tokens.rs:1302` (`Amount`),
`tokens.rs:1366` (`Volume`), `tokens.rs:1404` (`Day`), `tokens.rs:1429` (`HolderState`),
`tokens.rs:1474` (`TransferData`),
`rust/psibase/src/services/token_types/name.rs:75`,
`rust/psibase/src/services/token_types/content_id.rs:68`,
`rust/psibase/src/services/token_types/precision.rs:78`; test
`packages/user/Tokens/service/src/tests.rs:5471`


### 4.4 Client plugin

The client plugin is the part of the token wallet that runs on the user's device. It is one wasm
module, served by the `tokens` service as `/client/client-plugin.wasm`. It holds the user's
holdings as tables, keeps them current from the service's events, answers reads, and turns what
the user asks for into transactions. A **view** is a program that draws the wallet (the web page,
the terminal view). A view holds no logic: it calls the plugin and draws what the plugin answers.

The interface is declared in the crate `tokens-client-api`
(`packages/user/Tokens/client-plugin/api/src/lib.rs`). It has two parts: the interface `tokens`
(what a view, or another app's plugin, may ask) and the interface `tokens.events` (what the plugin
tells its views).

**How a view calls the plugin.** A view sends a request that names a method and carries the packed
arguments; the host (the program the plugin runs under: the browser's supervisor, or the terminal
client `psicl`) delivers it and brings the reply back. In Rust a view calls through the generated
proxy, for example `api::api::Proxy(Remote::to(host::service())).balances(Page::first(10))`
(`packages/user/Tokens/cli-view/src/lib.rs`, the function `plugin`). From a terminal the same call
is `psicl call tokens balances '{"page":{"first":10}}'`
(`packages/user/Tokens/client-plugin/README.md`).

**How a view receives events.** The plugin sends each event of `tokens.events` to all of its own
views. A view implements the handler trait `events::ApiHandler` and passes incoming messages to
`events::api_dispatch` (`packages/user/Tokens/cli-view/src/lib.rs`, `impl EventsHandler for
View`). An event says what changed; the view then reads again what it shows.

**The host signs the plugin in.** The host calls `login` once, first. On it the plugin starts one
task. The task sends one query to the node on the event socket. The node answers at a block and
then sends the token service's events from the next block on. The plugin applies each block's
events to what it holds and tells its views what changed.

**What the plugin holds.** It holds the first page (at most 100 rows) of each of the user's lists,
kept current by events. A read of a later page goes to the node, one query a call, and is not kept
current. The plugin never claims a total it does not have: `Summary::more_*` and `has_next_page`
say where a list goes on.

**A command replies when its transaction was applied.** A command is a method that changes
something on the chain. It answers a `Receipt`. The plugin (1) records a `Request` row, (2) hands
one transaction to the host, which asks the user where that is needed, signs it and sends it, and
(3) replies only when the node said the transaction was applied in a block, or replies with a
failure. There is no reply "sent, wait and see". A failure has a kind: `chain` (the chain refused;
the text is the service's sentence), `declined` (the user said no), `unknown-outcome` (no word
came back; it may have been applied), and others of the host.

**A `Receipt`** is the answer of an applied command: the request's number, the transaction's id,
the block (where the host named it), and a sentence a view can show as it is, such as "Sent 5.0000
psi to @bob: applied in block 12". An account in that sentence is written `@name`, and `names`
lists those accounts.

**A `Request` row** is the plugin's record of a command: what was asked in words ("send 5 psi to
bob"), its status (`asked`, then `confirmed` or `failed`), the failure's sentence and kind, and
the transaction's id. The event `request_changed` carries the row each time it is written. A view
uses the rows to show what is in progress and what failed. They live as long as the plugin's
instance does.

**The change itself arrives as events.** A receipt says the transaction was applied. The new
balance, the waiting transfer that went, and so on reach the view as events of that block (see
Events).

**Paging.** Every list takes a `Page` and answers a `Connection`. A `Page` is `first` (a count)
with an optional `after` (a cursor), or `last` with an optional `before`. A `Connection` has
`edges` (each a `node` and its `cursor`), `page_info` (`has_next_page`, `has_previous_page`,
`start_cursor`, `end_cursor`) and `block` (the block it was read at; 0 where it does not come from
the chain). A page has at most 100 rows. A cursor is only ever one that an earlier answer gave.

**Amounts.** An amount is decimal text with the token's number of decimal places ("12.5000" for a
token with 4 places). A view never does arithmetic on places: `amount_typed`, `to_units` and
`to_decimal` do it. The "smallest unit" of a token is 10 to the power of minus its places; `units`
is an amount counted in that unit.

**Addresses.** Every amount of a token is at one address `{trustee, beneficiary, kind, tag}`: the
trustee holds it for the beneficiary. Below, `{alice, alice, 0}` is alice's own balance; `{bob,
alice, 1, tag}` is a transfer from bob that waits for alice (kind 1, the "temporary escrow");
`{exchange, alice, 16}` is what `exchange` holds for alice under its type 16. "Escrow" means any
address that is not an own balance.

**Words used for every method below.**

- *Own view*: the code checks the request's ORIGIN and nothing else: the app whose view started
  the request must be the wallet's own service (`host::origin() == host::service()`,
  `packages/user/Tokens/client-plugin/src/plugin.rs:257`). Which view or plugin is the immediate
  sender is not checked. Any other origin is refused with `<origin> may not give the wallet's
  commands`.
- *Another app's plugin*: the sender must be the plugin of another app. A view, the host and the
  wallet itself are refused with `this is for another app's plugin to ask`.
- *No caller check*: the method's code checks neither the origin nor the sender.
- *Signed in*: an account must be signed in; otherwise `Sign in first`.
- *The amount rule*: an amount that a command moves must be more than zero and have at most the
  token's places. Refusals: `Enter more than zero.`; `Enter a number with at most <n> decimal
  places.` (for a token with no places: `Enter a whole number.`); for a comma that does not group
  thousands: `A comma only groups thousands here: write 1,000.5 or 1000.5.`
- *The memo rule*: a memo is at most 80 bytes; otherwise `A memo may be at most 80 bytes`.
- *The token rule*: a token number that names no token is refused with `There is no token <id>`.
- *The account rule*: text that is not an account name is refused with `Not an account name:
  <text>`.
- *The page rule*: where a method reads the page's size itself, a page with no size is refused
  with ``a page needs a size: `first` or `last` `` and a page with both with ``a page is `first`
  (+ `after`) or `last` (+ `before`), not both``.
- *Waits for the first answer*: the read does not reply until the plugin has its first answer from
  the node. If the node refused the wallet's query, the read fails with the kind `refused` and the
  node's words.
- *The command events*: `request_changed` when the request is recorded, and `request_changed`
  again when the outcome is known. Later, when the events of the transaction's block arrive, the
  events of that step (see "Order of events").
- *The chain's refusals*: a command can also fail because the service refuses the transaction.
  That failure has the kind `chain` and the service's own sentence. Those sentences belong to the
  service's reference and are not repeated here.

The list of names in the generated schema (`schema-docs/tokens.md`, section 6) and the source
agree: 108 methods and 13 events, the same names and arguments. Where this text and that list
differ on a type name, the source is followed.

#### Methods

The 105 methods are in three groups: (a) the compiled-query method for the plugin's own views; (b)
the display-ready methods and commands of the wallet's own views; (c) the methods for other apps'
client plugins. Each method has its own entry; its first sentence is a one-line brief.

**Who may call each method is one table in the code**, `CALLERS` in
`packages/user/Tokens/client-plugin/src/callers.rs`. Every method of the interface has exactly one
class there, and the dispatcher holds a message to its method's class before the method's
arguments are read (`callers::check`). A method with no class is not answered, and the test
`packages/user/Tokens/client-plugin/tests/callers.rs` fails if a method of the interface has no
line. The broker stamps every message with its sender (`<app>/view` for one of an app's views,
`<app>` for that app's plugin, `host` for the broker) and its origin (the app whose view started
the chain of messages); the classes are rules over those two stamps:

| Class | The message must be |
|---|---|
| `Host` | from the broker itself |
| `OwnView` | from a view of the wallet, in a chain of messages that began in the wallet. Not the wallet's view's request passed on by another plugin, and not another app's plugin |
| `OtherApp` | from a plugin that is not the wallet's, in a chain of messages that began in that same app. A plugin called by a third app's plugin on the way is not it |
| `OwnData` | from a plugin that is not the wallet's; which page began the chain of messages is not asked. Such a method answers only about addresses of which the sender's own account is a party. The sender is the broker's stamp, never an argument, and the method reads by it, so nothing is in the answer that the asking app's own service does not hold already. No grant and no question |
| `Anyone` | anything the broker carries: the answer is public |

A message that is not of its method's class fails with the kind `not-the-caller` and a sentence
that names the method, for example "store may not call the wallet's `send`: it is for the
wallet's own page. Another app asks through the methods meant for it, and the person decides".

| Method | Class | Who that is | Further check in the method | Class at |
|---|---|---|---|---|
| `login` | `Host` | the broker (host) only |  | `callers.rs:70` |
| `summary` | `OwnView` | the wallet's own view |  | `callers.rs:72` |
| `card` | `OtherApp` | another app's plugin, for its own page | the method's own check says which app (the landing page's plugin) | `callers.rs:75` |
| `balances` | `OwnView` | the wallet's own view |  | `callers.rs:76` |
| `waiting` | `OwnView` | the wallet's own view |  | `callers.rs:77` |
| `held_for_me` | `OwnView` | the wallet's own view |  | `callers.rs:78` |
| `token` | `Anyone` | anyone |  | `callers.rs:79` |
| `token_stats` | `Anyone` | anyone |  | `callers.rs:80` |
| `find_token` | `Anyone` | anyone |  | `callers.rs:81` |
| `pql` | `OwnView` | the wallet's own view |  | `callers.rs:82` |
| `issued_tokens` | `OwnView` | the wallet's own view |  | `callers.rs:83` |
| `acceptance_state` | `OwnView` | the wallet's own view |  | `callers.rs:84` |
| `history` | `OwnView` | the wallet's own view |  | `callers.rs:85` |
| `permissions` | `OwnView` | the wallet's own view |  | `callers.rs:86` |
| `requests` | `OwnView` | the wallet's own view |  | `callers.rs:87` |
| `profile_of` | `OwnView` | the wallet's own view |  | `callers.rs:88` |
| `home` | `OwnView` | the wallet's own view |  | `callers.rs:90` |
| `accounts` | `OwnView` | the wallet's own view |  | `callers.rs:91` |
| `groups` | `OwnView` | the wallet's own view |  | `callers.rs:92` |
| `figures` | `OwnView` | the wallet's own view |  | `callers.rs:93` |
| `waiting_rows` | `OwnView` | the wallet's own view |  | `callers.rs:94` |
| `activity` | `OwnView` | the wallet's own view |  | `callers.rs:95` |
| `token_history` | `OwnView` | the wallet's own view |  | `callers.rs:96` |
| `address_history` | `OwnView` | the wallet's own view |  | `callers.rs:97` |
| `address_at` | `OwnView` | the wallet's own view |  | `callers.rs:98` |
| `holders` | `OwnView` | the wallet's own view |  | `callers.rs:99` |
| `holder` | `OwnView` | the wallet's own view |  | `callers.rs:100` |
| `form` | `OwnView` | the wallet's own view |  | `callers.rs:101` |
| `place` | `OwnView` | the wallet's own view |  | `callers.rs:102` |
| `amount_typed` | `OwnView` | the wallet's own view |  | `callers.rs:103` |
| `link` | `OwnView` | the wallet's own view |  | `callers.rs:104` |
| `link_to` | `OwnView` | the wallet's own view |  | `callers.rs:105` |
| `link_back` | `OwnView` | the wallet's own view |  | `callers.rs:106` |
| `liveness` | `OwnView` | the wallet's own view |  | `callers.rs:107` |
| `send` | `OwnView` | the wallet's own view |  | `callers.rs:109` |
| `accept` | `OwnView` | the wallet's own view |  | `callers.rs:110` |
| `decline` | `OwnView` | the wallet's own view |  | `callers.rs:111` |
| `cancel` | `OwnView` | the wallet's own view |  | `callers.rs:112` |
| `accept_all` | `OwnView` | the wallet's own view |  | `callers.rs:113` |
| `accept_all_form` | `OwnView` | the wallet's own view |  | `callers.rs:114` |
| `withdraw` | `OwnView` | the wallet's own view |  | `callers.rs:115` |
| `deposit` | `OwnView` | the wallet's own view |  | `callers.rs:116` |
| `deposit_for` | `OwnView` | the wallet's own view |  | `callers.rs:117` |
| `burn` | `OwnView` | the wallet's own view |  | `callers.rs:118` |
| `set_token_state` | `OwnView` | the wallet's own view |  | `callers.rs:119` |
| `accept_token` | `OwnView` | the wallet's own view |  | `callers.rs:120` |
| `create` | `OwnView` | the wallet's own view |  | `callers.rs:122` |
| `create_with` | `OwnView` | the wallet's own view |  | `callers.rs:123` |
| `create_named` | `OwnView` | the wallet's own view |  | `callers.rs:124` |
| `set_issuer_name` | `OwnView` | the wallet's own view |  | `callers.rs:125` |
| `create_proxied` | `OwnView` | the wallet's own view |  | `callers.rs:126` |
| `allow_holder` | `OwnView` | the wallet's own view |  | `callers.rs:127` |
| `deny_holder` | `OwnView` | the wallet's own view |  | `callers.rs:128` |
| `forget_holder` | `OwnView` | the wallet's own view |  | `callers.rs:129` |
| `mint` | `OwnView` | the wallet's own view |  | `callers.rs:130` |
| `take` | `OwnView` | the wallet's own view |  | `callers.rs:131` |
| `freeze` | `OwnView` | the wallet's own view |  | `callers.rs:132` |
| `set_proxies` | `OwnView` | the wallet's own view |  | `callers.rs:133` |
| `give_up_proxy` | `OwnView` | the wallet's own view |  | `callers.rs:134` |
| `cancel_token` | `OwnView` | the wallet's own view |  | `callers.rs:135` |
| `sweep` | `OwnView` | the wallet's own view |  | `callers.rs:136` |
| `set_flag` | `OwnView` | the wallet's own view |  | `callers.rs:137` |
| `set_history` | `OwnView` | the wallet's own view |  | `callers.rs:138` |
| `set_icon` | `OwnView` | the wallet's own view |  | `callers.rs:139` |
| `remove_icon` | `OwnView` | the wallet's own view |  | `callers.rs:140` |
| `sub_accounts` | `OwnView` | the wallet's own view |  | `callers.rs:142` |
| `sub_accounts_of` | `OwnView` | the wallet's own view |  | `callers.rs:143` |
| `create_sub_account` | `OwnView` | the wallet's own view |  | `callers.rs:144` |
| `sub_deposit` | `OwnView` | the wallet's own view |  | `callers.rs:145` |
| `sub_withdraw` | `OwnView` | the wallet's own view |  | `callers.rs:146` |
| `sub_move` | `OwnView` | the wallet's own view |  | `callers.rs:147` |
| `set_offer` | `OwnView` | the wallet's own view |  | `callers.rs:148` |
| `transfer` | `OwnView` | the wallet's own view |  | `callers.rs:149` |
| `set_order` | `OwnView` | the wallet's own view |  | `callers.rs:150` |
| `set_up_escrow` | `OwnView` | the wallet's own view |  | `callers.rs:151` |
| `custody` | `OwnView` | the wallet's own view |  | `callers.rs:152` |
| `watch` | `OwnView` | the wallet's own view |  | `callers.rs:154` |
| `allow` | `OwnView` | the wallet's own view |  | `callers.rs:155` |
| `revoke` | `OwnView` | the wallet's own view |  | `callers.rs:156` |
| `payment_permissions` | `OwnView` | the wallet's own view |  | `callers.rs:157` |
| `revoke_payment` | `OwnView` | the wallet's own view |  | `callers.rs:158` |
| `decisions` | `OwnView` | the wallet's own view |  | `callers.rs:159` |
| `request` | `OwnView` | the wallet's own view |  | `callers.rs:160` |
| `decide` | `OwnView` | the wallet's own view |  | `callers.rs:161` |
| `decide_standing` | `OwnView` | the wallet's own view |  | `callers.rs:162` |
| `cancel_request` | `OtherApp` | another app's plugin, for its own page | only the app that made the request | `callers.rs:164` |
| `readers` | `OwnView` | the wallet's own view |  | `callers.rs:165` |
| `forget_reader` | `OwnView` | the wallet's own view |  | `callers.rs:166` |
| `request_read` | `OtherApp` | another app's plugin, for its own page | the person is asked | `callers.rs:169` |
| `acceptance` | `OtherApp` | another app's plugin, for its own page | needs the read grant | `callers.rs:170` |
| `acceptances` | `OtherApp` | another app's plugin, for its own page | needs the read grant | `callers.rs:171` |
| `balances_of_user` | `OtherApp` | another app's plugin, for its own page | needs the read grant | `callers.rs:172` |
| `issued_by_user` | `OtherApp` | another app's plugin, for its own page | needs the read grant | `callers.rs:173` |
| `balance_of_user` | `OtherApp` | another app's plugin, for its own page | needs the read grant | `callers.rs:174` |
| `sources_of_user` | `OtherApp` | another app's plugin, for its own page | needs the read grant | `callers.rs:175` |
| `pay` | `OtherApp` | another app's plugin, for its own page | the expected user (`standing::may_ask`) | `callers.rs:177` |
| `my_permission` | `OtherApp` | another app's plugin, for its own page |  | `callers.rs:178` |
| `give_up` | `OtherApp` | another app's plugin, for its own page |  | `callers.rs:179` |
| `request_permission` | `OtherApp` | another app's plugin, for its own page |  | `callers.rs:180` |
| `request_payment` | `OtherApp` | another app's plugin, for its own page |  | `callers.rs:182` |
| `to_units` | `Anyone` | anyone |  | `callers.rs:183` |
| `to_decimal` | `Anyone` | anyone |  | `callers.rs:184` |
| `accept_into` | `OtherApp` | another app's plugin, for its own page |  | `callers.rs:185` |
| `refuel` | `OtherApp` | another app's plugin, for its own page | the plugin of the service the network names as billing only | `callers.rs:188` |
| `first_fuel` | `OwnData` | another app's plugin, about that app's own account | the plugin of the service the network names as billing only | `callers.rs:192` |
| `held_by_app` | `OwnData` | another app's plugin, about that app's own account |  | `callers.rs:195` |

Notes to the table.

- A line number without a file in the last column is a line of
  `packages/user/Tokens/client-plugin/src/callers.rs`.
- "Needs the read grant" is checked by `readers_app`
  (`packages/user/Tokens/client-plugin/src/plugin.rs:1417`): signed in, and a row of the
  device's table `Reader` for this user and that app with `allowed` true.
- `pay` also requires the expected user (`standing::may_ask`,
  `packages/user/Tokens/plugin/src/standing.rs:220`).
- Some methods still make the older check of their own inside the method (`own_view_only`,
  `packages/user/Tokens/client-plugin/src/plugin.rs:259`; `calling_app`, `plugin.rs:458`). The
  class in the table is checked first, by the dispatcher.


#### Methods (a): query schema for the plugin's own views

One method, `pql`, serves a query schema to the plugin's own views.

**What schema it serves.** The plugin answers a compiled query with the same dispatcher the token
package's query service uses, over a root of its own whose fields read the plugin's memory ("the
picture") where the service's read its tables. The fields have the names, arguments and types of
the query service's fields, in the same places, because a compiled query names a field by its
place and carries a signature of the definitions it was compiled for. So the schema mirrors the
query service's schema; no crate is shared for it
(`packages/user/Tokens/client-plugin/src/picture.rs:1`, the module's own description).

**What is answered from memory.** Only three things: `mine` and `heldByMe` for the signed-in
account, where the picture holds that list whole; and `token(tokenId)` (and the `token` of a row)
where the token's details are held. The fields `address` and `offer` are stand-ins that hold a
place and answer nothing. A query that uses any other field, one of these for another account, or
a list the picture holds only in part, is a "miss": the whole query is sent to the query service.
The types of the answer are the query service's and belong to its reference.


##### `pql` (plugin method)

`pql(query: Vec<u8>) -> Vec<u8>`

A compiled query of the token service, answered from the plugin's memory where it can be.

`query` is the body a client would post to the service's `/pql`. If the plugin is live and holds
everything the query selects (the account's rows, where it holds the list whole, and token details
it has read), it answers with the same bytes the service would, and asks the node nothing. If
anything is missing, the whole query goes to the service; the details of the tokens found missing
are then read into the plugin's memory (at most 100 such tokens) and kept current by events.

- Arguments: `query` the compiled query's bytes.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:82`).
- On chain: nothing.
- Emits: nothing.
- Refused when: not the own view; or the service refuses the query (its words).
- See also: `token`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2154`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2188`;
`packages/user/Tokens/client-plugin/src/state.rs:1049`;
`packages/user/Tokens/client-plugin/src/picture.rs:1`

#### Methods (b): display-ready methods the views call today

These are the methods of the wallet's own views: the session, the reads, the display-ready answers
(the plugin says every word so that every view shows the same), the forms and links, and the
commands. Most check that the caller is the wallet's own view; the table above says which do not.


##### `login` (plugin method)

`login(user: String, service: String, chain: String)`

The host tells the plugin that it may start.

The plugin does not read the three arguments: its runtime keeps who is signed in, under which name
the plugin is deployed, and which network it is. What `login` does is start, once, the task that
keeps the tables current (see the introduction). A second call starts nothing.

- Arguments: `user` the signed-in account (empty for nobody); `service` the app name of this
  plugin; `chain` the network's id. All three are unused by this method.
- Caller: the host only. Class `Host` (`callers.rs:70`).
- On chain: nothing. It causes one query on the node's event socket.
- Emits: nothing itself. The task it starts emits `token_changed`, `balance_changed`,
  `escrow_changed` and `synced` when the first answer arrives.
- Refused when: the sender is not the host: `only the broker signs a plugin in`.
- See also: `summary`, `liveness`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2091`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2009`;
`packages/user/Tokens/client-plugin/src/state.rs:973`

##### `summary` (plugin method)

`summary() -> Summary`

Who is signed in, as of which block, live or not, and how many rows of each kind.

It waits for the first answer. If the node refused the wallet's query it does not fail: it answers
at once with `status` `failed` and the node's words in `reason`. The counts are of the rows the
plugin holds; `more_balances`, `more_waiting` and `more_held` say that a list has more rows at the
node.

- Arguments: none.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:72`).
- On chain: nothing; nothing is asked of the node.
- Emits: nothing.
- Refused when: never.
- See also: `liveness`, `home`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2099`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2022`;
`packages/user/Tokens/client-plugin/src/state.rs:1152`; test
`packages/user/Tokens/client-plugin/tests/wallet.rs:148`

##### `card` (plugin method)

`card() -> Card`

What the wallet says of itself on the user's landing page.

The card has the title "Wallet", the first two balances as lines ("and more" where there are
more), and a notice such as "2 waiting for you to accept". For nobody signed in the one line is
"Sign in to see what you hold"; for no balance, "You hold no tokens yet".

- Arguments: none.
- Caller: the plugin of the landing page (`www`), for its own page, and nobody else: class
  `OtherApp` (`callers.rs:50`), and the method's own check that the app is the landing page
  (`packages/user/Tokens/client-plugin/src/plugin.rs:2016`). The wallet's own view is not
  answered.
- On chain: nothing.
- Emits: nothing.
- Refused when: any other caller: `a card is for the landing page; another app asks for balances
  with balances_of_user`. Waits for the first answer.
- See also: `balances_of_user`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2107`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2029`

##### `balances` (plugin method)

`balances(page: Page) -> Connection<BalanceLine>`

The user's lines by token number, each with its token's details.

A line exists for every token that something of the user's mentions: a balance, something that
waits, something held. `accepted` says whether the line is a real balance. The first rows come
from the plugin's tables. Where the user has more rows at the node, the last page of the tables
says `has_next_page`, and its `end_cursor` continues at the node. Pages at the node are read
forward only, one query a call, at the block the answer names, and are not kept current; such a
page may be short or empty and still have a next page.

- Arguments: `page` the stretch of the list to return (`first` + `after`, or `last` + `before`; at
  most 100
  rows).
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:76`).
- On chain: nothing. A page past the tables is one query of the token service.
- Emits: nothing.
- Refused when: a cursor that continues at the node is used with `last` or `before`: ``past the
  first rows a list is read forward: `first` and `after` ``. Waits for the first answer.
- See also: `figures`, `accounts`, `balances_of_user` (for other apps).

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2117`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2067`;
`packages/user/Tokens/client-plugin/src/plugin.rs:40`; test
`packages/user/Tokens/client-plugin/tests/wallet.rs:495`

##### `waiting` (plugin method)

`waiting(page: Page) -> Connection<PendingTransfer>`

The transfers that wait, both ways.

`incoming` true: sent to the user, who may `accept` or `decline` it. `incoming` false: sent by the
user, who may `cancel` it. `memo` is what the sender wrote; it is read from the history and is
empty where that could not be read. `settling` is set while the row is in an `accept_all`
transaction that this plugin sent.

- Arguments: `page` the stretch of the list to return (`first` + `after`, or `last` + `before`; at
  most 100
  rows); paging as `balances`.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:77`).
- On chain: nothing.
- Emits: nothing.
- Refused when: as `balances`.
- See also: `waiting_rows`, `accept`, `decline`, `cancel`, `accept_all`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2122`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2116`; test
`packages/user/Tokens/client-plugin/tests/wallet.rs:177`

##### `held_for_me` (plugin method)

`held_for_me(page: Page) -> Connection<Held>`

What accounts hold for the user, other than transfers that wait.

Each row is one escrow whose beneficiary is the user: an app's holding, fuel, and also the user's
own sub-accounts (the custodian is then the user). `withdrawable` and `whole_only` come from the
escrow's terms.

- Arguments: `page` the stretch of the list to return (`first` + `after`, or `last` + `before`; at
  most 100
  rows); paging as `balances`.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:78`).
- On chain: nothing.
- Emits: nothing.
- Refused when: as `balances`.
- See also: `withdraw`, `sub_accounts`, `groups`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2127`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2152`

##### `token` (plugin method)

`token(id: u32) -> Option<TokenInfo>`

One token's public details by its number.

Answered from the tables where the wallet mentions the token; otherwise one query of the node,
whose answer is not kept.

- Arguments: `id` the token's number.
- Caller: anyone: the answer is public. Class `Anyone` (`callers.rs:79`).
- On chain: nothing.
- Emits: nothing.
- Refused when: never; a token that does not exist answers nothing.
- See also: `find_token`, `token_stats`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2132`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2184`;
`packages/user/Tokens/client-plugin/src/plugin.rs:211`

##### `token_stats` (plugin method)

`token_stats(id: u32) -> Option<TokenStats>`

A token's public totals of use, read now.

How many transfers and how much volume, how many movements into or out of another account's
keeping, how many holders, what was issued and retired, and the day the totals are of. No event
says each change of these, so a view that shows them asks again.

- Arguments: `id` the token's number.
- Caller: anyone: the answer is public. Class `Anyone` (`callers.rs:80`).
- On chain: nothing; one query of the node.
- Emits: nothing.
- Refused when: never; a token that is not there answers nothing.
- See also: `token`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2137`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2193`

##### `find_token` (plugin method)

`find_token(name: String) -> Option<TokenInfo>`

A token by what a person types.

The text is read by the one display rule, backwards (`tokens_core::name::typed`), after it is
trimmed and lower-cased:

| Typed | Read as |
|---|---|
| "3", "#3" | the token of that number |
| "alice.#3" | the token of that number where `alice` is its issuer; refused where it is another account's ("alice.#3 is not a token: token 3 is bob.gold.") |
| "mybank.usd-savings" | the token named `usd-savings` by the account `mybank` |
| "psi" (one word) | the token named `psi` by the account `psi` |

The part before the last dot has to be an account's name. Every label the plugin shows
(`TokenInfo.label`) reads back as its token.

- Arguments: `name` what a person typed to name a token: a label or a number.
- Caller: anyone (`Anyone`, `callers.rs:81`): the answer is public.
- On chain: nothing; a name is one query of the node (`tokenByName`), a number one (`token`).
- Emits: nothing.
- Refused when: the text has none of the forms: `That is not a token. Write what it is called,
  like psi or alice.gold, or its number.`; the number 0:
  `There is no token 0`; a number written with an account that is not the issuer of the
  token of that number: `bob.#3 is not a token: token 3 is alice.gold.` A well-formed name
  that no token has is not refused: the answer is nothing.
- See also: `token`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2133`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2192`;
`packages/user/Tokens/plugin/src/logic.rs:887`; `packages/user/Tokens/core/src/name.rs:95`

##### `issued_tokens` (plugin method)

`issued_tokens(page: Page) -> Connection<TokenInfo>`

The tokens the user issues: the tokens it created.

A token's issuer never changes, so the list only grows by the user's own `create` (and loses a
cancelled token whose record was removed). The first page is a table read once from the node;
later pages are read from the node, forward only.

- Arguments: `page` the stretch of the list to return (`first` + `after`, or `last` + `before`; at
  most 100
  rows).
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:83`).
- On chain: nothing.
- Emits: nothing. (`issued_changed` says when to read it again.)
- Refused when: not the own view; as `balances` for the node's pages.
- See also: `issued_by_user` (for other apps), `create`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2160`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2243`;
`packages/user/Tokens/client-plugin/src/plugin.rs:1965`; test
`packages/user/Tokens/client-plugin/tests/wallet.rs:980`

##### `acceptance_state` (plugin method)

`acceptance_state(token: u32) -> Acceptance`

Where the user stands with one token.

"Accepting a token" means agreeing to its issuer's terms; from then on the account has a balance
of it. The answer says whether the user has accepted (`accepted`), what the issuer recorded for
the user in advance (`standing`: `none`, `approved`, `rejected`), and whether accepting now would
fail (`refused`: not accepted, rejected by the issuer, and the issuer still chooses the token's
holders).

- Arguments: `token` the token's number.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:84`).
- On chain: nothing; one query of the node.
- Emits: nothing.
- Refused when: not the own view; not signed in.
- See also: `accept_token`, `acceptance` (for other apps), `holder`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2165`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2256`;
`packages/user/Tokens/plugin/src/logic.rs:699`

##### `history` (plugin method)

`history(token: u32, page: Page) -> Connection<Activity>`

The user's movements, newest first.

Each row is one transfer of the service's history log that names the user (an entry that is
no movement of funds is no row). Nothing is left out: what the billing service did with the
user's fuel is a row as any other. A transfer that waited is two movements, each with its own
memo; for the one that ended it, `sent_memo` is what the sender said (the service answers it
with the entry, as `waited`).
A row's cursor is the transfer's number in decimal digits. The page is read for the block the tables are at, so a view
never shows a balance that has moved beside a history that has not.

- Arguments: `token` one token, or 0 for all; `page` with `first` and `after` only.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:85`).
- On chain: nothing; one query of the node.
- Emits: nothing. (`history_changed` says when to read it again.)
- Refused when: the page is not forward: ``history is read from the newest back: `first` and
  `after` ``; a page larger than the paging rule allows; `the wallet's answer is not text` where
  the node's answer cannot be read. Waits for the first answer. For nobody signed in it answers
  an empty page.
- See also: `activity`, `address_history`, `token_history`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2175`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2270`;
`packages/user/Tokens/client-plugin/src/plugin.rs:1455`

##### `permissions` (plugin method)

`permissions(page: Page) -> Connection<StandingPermission>`

The standing permissions the user gave for payments to an app's own balance.

A standing permission lets one app take payments of one token without asking each time, within
limits. It is kept on this device only. A row that cannot be read is still listed (with empty
limits), so that it can be taken back.

- Arguments: `page` the stretch of the list to return (`first` + `after`, or `last` + `before`; at
  most 100
  rows) of the device's table.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:86`).
- On chain: nothing; nothing is asked of the node beyond token details.
- Emits: nothing.
- Refused when: not the own view.
- See also: `allow`, `revoke`, `payment_permissions`, `pay`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2181`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2809`;
`packages/user/Tokens/plugin/src/standing.rs:1`

##### `requests` (plugin method)

`requests(page: Page) -> Connection<Request>`

The commands this instance of the plugin recorded, newest first.

- Arguments: `page` the stretch of the list to return (`first` + `after`, or `last` + `before`; at
  most 100
  rows).
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:87`).
- On chain: nothing.
- Emits: nothing.
- Refused when: never.
- See also: the event `request_changed`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2184`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2888`; test
`packages/user/Tokens/client-plugin/tests/wallet.rs:321`

##### `profile_of` (plugin method)

`profile_of(account: String) -> Option<Person>`

An account's display name and picture, for showing beside its name.

The data is the `profiles` service's. Its plugin decides whether the wallet may read it and asks
the user the first time. A view asks for one account at a time, as it shows them.

- Arguments: `account` the account's name.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:88`).
- On chain: nothing. It calls the profiles client plugin (`profile`).
- Emits: nothing.
- Refused when: not the own view; the user refused: the failure has the kind `declined`, and a
  view shows the plain name.
- See also: none.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2204`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2837`

##### `home` (plugin method)

`home() -> Home`

The head of the wallet's first screen, in words.

"3 tokens", "2 transfers waiting for you", one transfer that waits (the last the plugin holds in
the order of their keys, token then address, which is not the order of time: "@bob sent you 5.0000
psi", its memo, "Open it to accept or decline"), and the liveness line. For nobody signed in,
`empty` is "Sign in to see what you hold."

- Arguments: none.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:90`).
- On chain: nothing; from what the plugin holds.
- Emits: nothing.
- Refused when: not the own view.
- See also: `summary`, `figures`, `liveness`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2211`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2389`;
`packages/user/Tokens/client-plugin/src/show.rs:876`

##### `accounts` (plugin method)

`accounts(token: u32, page: Page) -> Connection<AccountRow>`

The user's accounts as rows, in groups.

First the user's own (each listed balance, then that token's sub-accounts), then what each keeper
(trustee) holds for them. Listed are the tokens the user has some of or set to accept, and any
other of which something waits or is held for them. Each row has its words and actions (`shown`)
and a fixed route `/token/<id>/<trustee>/<type>[/<tag>]`.

- Arguments: `token` one token, or 0 for every token; `page` the stretch of the list to return
  (`first` + `after`, or `last` + `before`; at most 100
  rows).
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:91`).
- On chain: nothing; from what the plugin holds (the first page of each list).
- Emits: nothing.
- Refused when: not the own view. Waits for the first answer.
- See also: `groups`, `figures`, `balances`, `held_for_me`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2221`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2439`;
`packages/user/Tokens/client-plugin/src/plugin.rs:1794`

##### `groups` (plugin method)

`groups(token: u32, fuel: Option<FuelSaid>, rows: u32) -> Groups`

One token's balances in three groups, laid out for every view.

The groups are: yours (the balance and the user's sub-accounts), held for you (the user is the
beneficiary), held by you for others (the user is the trustee). Each row has a name, a figure,
marks for its terms, the actions its terms allow this user (as drafts for `form` and `place`), and
a note where the user may not move it. It is read from the node at a block and is not kept
current.

- Arguments: `token` the number of the token whose addresses are shown, grouped; `fuel` what the
  billing service's plugin told the view about the
  user's fuel, if it did (the wallet's plugin asks the billing service nothing itself); `rows` how
  many rows of each of the service's two lists to read at most: 0 means 100, the most is 1000.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:92`).
- On chain: nothing; one or more queries of the node (100 rows of each list a query).
- Emits: nothing. A view asks again when `balance_changed` or `escrow_changed` names the token,
  and after its own commands.
- Refused when: not the own view; not signed in; the token rule.
- See also: `figures`, `accounts`, `form`, `place`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2234`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2445`;
`packages/user/Tokens/client-plugin/src/show.rs:2052`; tests
`packages/user/Tokens/client-plugin/tests/groups.rs:41`

##### `figures` (plugin method)

`figures(fuel: Option<FuelSaid>, page: Page) -> Connection<TokenFigures>`

The list of the user's tokens, each with three figures.

The figures are the totals of the three groups of `groups`: yours, held for you, held by you. They
come from what the plugin holds, kept current by events. `waiting` and `to_claim` say that
something waits for the user to claim.

- Arguments: `fuel` as `groups`; `page` the stretch of the list to return (`first` + `after`, or
  `last` + `before`; at most 100
  rows) (in the order of the tokens' numbers).
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:93`).
- On chain: nothing.
- Emits: nothing.
- Refused when: not the own view. Waits for the first answer.
- See also: `groups`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2241`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2567`;
`packages/user/Tokens/client-plugin/src/show.rs:2003`; test
`packages/user/Tokens/client-plugin/tests/wallet.rs:4229`

##### `waiting_rows` (plugin method)

`waiting_rows(page: Page, from_now_on: bool) -> Connection<WaitingRow>`

`waiting`, with each row's words and actions.

- Arguments: `page` as `waiting`; `from_now_on` true lets a row offer "Always accept <token>".
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:94`).
- On chain: nothing.
- Emits: nothing.
- Refused when: not the own view; as `waiting`.
- See also: `waiting`, `place`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2246`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2618`;
`packages/user/Tokens/client-plugin/src/show.rs:1185`

##### `activity` (plugin method)

`activity(token: u32, address: Option<Address>, page: Page) ->
Connection<ActivityRow>`

The user's movements as sentences, newest first.

Each row has a title ("Sent to @bob"), the memo, the figure with its sign, and the time. The
service is asked for the user's history with no filter (of the token, where one is named).
With `address`, the plugin keeps the movements in and out of that address, so a page can show
fewer rows than were asked for, or none, and still have a next page: it goes on from the last
entry the service read. Nothing else is left out: a movement of the user's fuel is a row as
any other.

- Arguments: `token` one token, or 0 for all; `address` one address, or none for everything;
  `page` with `first` and `after`.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:95`).
- On chain: nothing; queries of the node as `history`.
- Emits: nothing.
- Refused when: not the own view; as `history`.
- See also: `history`, `address_history`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2257`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2334`;
`packages/user/Tokens/client-plugin/src/show.rs:675`; test
`packages/user/Tokens/client-plugin/tests/wallet.rs:3258`

##### `token_history` (plugin method)

`token_history(token: u32, page: Page) -> TokenHistory`

A token's whole history, for its issuer: `TokenHistory { kept: bool, rows: Connection<Activity> }`.

It is answered only for the issuer of a token that was created to let its issuer see all; the
service refuses anyone else. A token keeps the record of its transfers only while its issuer has
it on (settings bit 8; `TokenInfo.keeps_history`). While it keeps none the answer is `kept` false
with no rows, which is a state of the token and no failure, and the node is not asked. The
service's refusal that the token keeps no history (the record was turned off after the plugin
last heard of the token) is answered the same way.

- Arguments: `token` the number of the token whose whole history is listed; `page` with `first` and
  `after`.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:96`).
- On chain: nothing; one query of the node where the token keeps the record, none where it does
  not.
- Emits: nothing.
- Refused when: not the own view; as `history`; any other refusal of the service, in the
  service's words.
- See also: `holders`, `set_history`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2262`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2274`

##### `address_history` (plugin method)

`address_history(token: u32, address: Address, page: Page) -> Connection<Activity>`

The movements in and out of one address of a token.

Nothing is left out of it, the fuel's own movements included.

- Arguments: `token` the number of the token the address is read in (not 0); `address` the address
  whose transfers in and out are listed (trustee, beneficiary, kind, tag); `page` with `first` and
  `after`.
- Caller: the wallet's own view. The service answers one of the address's two accounts. Class
  `OwnView` (`callers.rs:97`).
- On chain: nothing; one query of the node.
- Emits: nothing.
- Refused when: not the own view; `token` 0: `an address's history is of one token`; as `history`.
  (The address's tag is a number, so there is no tag text to refuse.)
- See also: `activity`, `address_at`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2264`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2177`

##### `address_at` (plugin method)

`address_at(token: u32, address: Address) -> AddressState`

What is at an address now.

The amount, whether a row exists there (it may hold nothing), and whether the issuer froze it. The
service answers the address's two accounts, and the issuer of a token that lets its issuer see
all. For a token whose issuer keeps its balances, the issuer's contract answers.

- Arguments: `token` the number of the token the address is read in; `address` the address asked
  about (trustee, beneficiary, kind, tag); the user must be allowed to read it.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:98`).
- On chain: nothing; one query of the node.
- Emits: nothing.
- Refused when: not the own view; the address is the unissued or retired address, or has a tag
  with kind 0: `Query failed: not an address`.
- See also: `custody`, `groups`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2271`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2190`;
`packages/user/Tokens/plugin/src/logic.rs:466`

##### `holders` (plugin method)

`holders(token: u32, first: u32, after: String) -> HolderPage`

A page of the accounts that accepted a token, for its issuer.

Each row has the account, its balance and whether it is frozen. The service answers the issuer of
a token that lets its issuer see all. This list does not use `Page` and `Connection`: it takes a
count and a cursor, and answers `next`.

- Arguments: `token` the number of a token the user issues, whose holders are listed; `first` how
  many rows; `after` the `next` of the page before,
  empty for the first page.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:99`).
- On chain: nothing; one query of the node.
- Emits: nothing.
- Refused when: not the own view; not signed in; the service's refusal.
- See also: `allow_holder`, `deny_holder`, `freeze`, `take`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2279`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2309`

##### `holder` (plugin method)

`holder(token: u32, account: String) -> String`

What a token's issuer recorded for an account in advance.

The answer is `none`, `approved` or `rejected`. The query service answers `account` itself and
the token's issuer and refuses anybody else (`packages/user/Tokens/query-service/src/lib.rs`,
the field `holder`).

- Arguments: `token` the number of the token the issuer's record is for; `account` the account asked
  about.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:100`).
- On chain: nothing; one query of the node.
- Emits: nothing.
- Refused when: not the own view.
- See also: `allow_holder`, `deny_holder`, `forget_holder`, `acceptance_state`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2283`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2328`

##### `form` (plugin method)

`form(draft: Draft) -> Form`

What a command asks, and what is wrong with the draft as it is.

A `Draft` is what a person has filled in so far for one command: a kind (`send`, `deposit`,
`accept`, ...) and the typed text. The form answers the fields in order, each with its label,
value, placeholder and problem; a note and a caution; the button's words; and `ready` (every
needed field is filled and nothing has a problem). It sends nothing. A view asks again whenever
the draft changes. A form refuses on a balance ("You have 1,204.5000 as of block 120.") only while
the plugin is live and its tables are at or past the block of the user's own last applied command;
otherwise the chain's refusal is the truth.

- Arguments: `draft` the kind and what was typed.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:101`).
- On chain: nothing. It may read from the node what the draft names and the plugin does not hold
  (a token by what it is called, a custodian's terms).
- Emits: nothing.
- Refused when: not the own view.
- See also: `place`, `accept_all_form`, `link`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2289`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2651`;
`packages/user/Tokens/client-plugin/src/ticket.rs:752`;
`packages/user/Tokens/client-plugin/src/state.rs:398`; test
`packages/user/Tokens/client-plugin/tests/wallet.rs:3040`

##### `place` (plugin method)

`place(draft: Draft) -> Receipt`

Does what a draft says.

It asks `form(draft)`, refuses where the form has a problem, and otherwise gives the command of
the draft's kind (`send` gives `send`, `between` gives `transfer` or `deposit`, and so on) with
the draft as the form completed it. The receipt, the events and the chain action are that
command's. Kinds that need no transaction (`watch`, `allow`, `revoke`,
`revoke-payment`) answer a receipt that has only `text` and `names`. `place` does not check
`Draft::fixed`.

- Arguments: `draft` the command.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:102`).
- On chain: the action of the command it gives.
- Emits: as the command it gives.
- Refused when: the form's problem (as it is); a field's problem: `<label>: <problem>`; a missing
  field: `<label> is missing.`; otherwise not ready: `There is no such token.`; kind
  `icon`: `An icon's file is the view's to read: it calls set_icon with the form's token and
  type.`; an unknown kind: `There is no form called "<kind>".`
- See also: `form`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2303`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2665`;
`packages/user/Tokens/client-plugin/src/ticket.rs:1514`

##### `amount_typed` (plugin method)

`amount_typed(text: String, token: u32) -> Typed`

Reads an amount as a person typed it.

".1" and "0.1" are the same; a comma only groups thousands ("1,000.5"). The answer has the amount
as the token writes it, the same grouped, the amount in the smallest unit as digits, and whether
it is zero. What is wrong is said in `problem`, not as a failure.

- Arguments: `text` what was typed; `token` the token whose places apply, or 0 where they are not
  known (then `units` is empty).
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:103`).
- On chain: nothing.
- Emits: nothing.
- Refused when: `token` is not 0 and names no token (the token rule).
- See also: `to_units`, `to_decimal`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2309`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2782`;
`packages/user/Tokens/client-plugin/src/show.rs:326`; tests
`packages/user/Tokens/client-plugin/tests/words.rs:10`

##### `link` (plugin method)

`link(route: String, query: String, root: String) -> Linked`

Reads an address of the wallet's.

The addresses are the web page's routes: `/`, `/send`, `/receive`, `/request`, `/invoice`,
`/deposit`, `/withdraw`, `/permission-request`, `/history`, `/token/<id>`, `/token?token=`,
`/settings`, `/issuer`. A token is named in a path by its number only, and by what it is called
only in a query (`/token?token=mybank.usd-savings`): a label has a dot wherever it is
`issuer.name`, and a site answers a path whose last name has a dot as a file's.
The answer says which it is (`what`), the draft it opens, and `problem` where the address is not
what it claims to be. A link that asks for a payment (`invoice`, `permission`, `deposit`,
`withdraw`) marks the members the user does not edit (`Draft::fixed`) and says where the user is
afterwards (`back_note`). A return address is followed only if it is an `https` page of the site
of the account the link is of (`<account>.<root>`); one that is refused is reported
(`back_refused`) and its text is never answered.

- Arguments: `route` the path ("/send"); `query` what follows the `?`; `root` the network's host
  with its port, as the view knows it (empty: no return address is followed).
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:104`).
- On chain: nothing; nothing is asked of the node.
- Emits: nothing.
- Refused when: never. An address the wallet does not read answers `what` empty and the problem
  `That is not an address the wallet reads.`
- See also: `link_to`, `link_back`, `form`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2316`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2790`;
`packages/user/Tokens/client-plugin/src/show.rs:1523`;
`packages/user/Tokens/client-plugin/src/show.rs:1417`; tests
`packages/user/Tokens/client-plugin/tests/words.rs:198`

##### `link_to` (plugin method)

`link_to(draft: Draft) -> String`

Makes the address for a draft: path and query.

A `send` draft makes a request for payment (`/send?to=...&token=...&amount=...&memo=...`). A
`deposit` or `withdraw` draft makes a custodian's page
(`/deposit?custodian=...&kind=...&token=...&amount=...`). The token is written by its number where
the draft has one. The view puts its own origin before the result.

- Arguments: `draft` the filled-in command (a `Draft`: its `kind` and the fields that kind uses)
  that the link should open.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:105`).
- On chain: nothing.
- Emits: nothing.
- Refused when: another kind of draft: `A link is made for a payment request, a deposit or a
  withdrawal.`
- See also: `link`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2323`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2797`;
`packages/user/Tokens/client-plugin/src/show.rs:1470`; test
`packages/user/Tokens/client-plugin/tests/words.rs:198`

##### `link_back` (plugin method)

`link_back(back: String, status: String) -> String`

Writes what the user did into a return address.

It puts `status=<status>` into the query of `back` (replacing a `status` that is there, before any
fragment). The result is what the view navigates to.

- Arguments: `back` a return address that `link` answered (`Linked::back`); `status` a word such
  as `paid`, `declined`, `allowed`.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:106`).
- On chain: nothing.
- Emits: nothing.
- Refused when: never.
- See also: `link`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2329`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2801`;
`packages/user/Tokens/client-plugin/src/show.rs:1454`

##### `liveness` (plugin method)

`liveness() -> Liveness`

Whether the wallet is being kept current, in words.

The state is one of `starting`, `live`, `silent` (the stream is open and nothing came for more
than 5 seconds), `ended` (being asked for again), `snapshot` (read once; the node sends no events
now), `failed` (the node refused the query). The answer also has a short label ("Live", "Stalled",
"Reconnecting", "Not live", "Connecting"), a sentence, the head block, the block the tables are
at, and when the node was last heard from.

- Arguments: none.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:107`).
- On chain: nothing; from what the host gave and the device's clock.
- Emits: nothing.
- Refused when: never.
- See also: the event `liveness_changed`, `summary`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2334`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2805`;
`packages/user/Tokens/client-plugin/src/show.rs:776`; test
`packages/user/Tokens/client-plugin/tests/words.rs:628`

##### `send` (plugin method)

`send(token: u32, to: String, amount: String, memo: String, require_ack: bool) -> Receipt`

Sends an amount from the user's balance to another account's balance.

What happens at the receiver is the service's rule. The payment lands in the receiver's balance
where the receiver has set the token to accept and `require_ack` is false. It waits, held under
the sender at `{user, to, 1, tag}`, where the receiver's setting is ask, or the receiver has not
accepted the token, or `require_ack` is true. It fails where the receiver rejects the token. The
receipt's text is "Sent <amount> <token> to @<to>".

- Arguments: `token` the number of the token paid with; `to` the receiver's account name; `amount`
  how much, decimal text;
  `memo` text for people, at most 80 bytes, may be empty; `require_ack` true makes the transfer
  wait for the receiver's acceptance even where it would land.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:109`).
- On chain: `transfer(token, {user, user, 0}, {to, to, 0}, amount, memo, data empty, flags, terms
  0)`, with `flags` 2 (wait) where `require_ack`, else 0.
- Emits: the command events. The block's events then include `history_changed`, `balance_changed`,
  and `escrow_changed` where the payment waits.
- Refused when: not the own view; not signed in; the account rule for `to`; the memo rule; the
  token rule; the amount rule. Refused input never reaches the host.
- See also: `cancel`, `transfer`, `form`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2348`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2897`; test
`packages/user/Tokens/client-plugin/tests/wallet.rs:321`

##### `accept` (plugin method)

`accept(token: u32, creditor: String, tag: u64, memo: String) -> Receipt`

The receiver accepts a transfer that waits for them.

All of it moves from the temporary escrow into the user's balance. It is a transfer of its own,
with the receiver's memo; both accounts' history keeps it beside what the sender said. If the user
has not accepted the token itself (the plugin asks the node), the service's `accept(token)` goes
first in the same transaction: the first payment of a token is accepted together with the token,
or not at all. The receipt's text is "Accepted <amount> <token> from @<creditor>".

- Arguments: `token` the number of the token of the waiting transfer; `creditor` who sent it; `tag`
  the transfer's tag, a 64-bit number (never 0),
  as `waiting` gave it; `memo` what the user says with it, may be empty.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:110`).
- On chain: where the token is not yet accepted, `accept(token)`; then `transfer(token, {creditor,
  user, 1, tag}, {user, user, 0}, the whole amount, memo, data empty, flags 0, terms 0)`.
- Emits: the command events. The block's events then include `history_changed`, `balance_changed`
  and `escrow_changed`.
- Refused when: not the own view; not signed in; the token rule; a tag of 0:
  `Query failed: not a waiting transfer`; the account rule; the plugin's tables hold no such
  transfer: `no such transfer is waiting (it may have been accepted or taken back)`; the memo
  rule. Waits for the first answer.
- See also: `decline`, `accept_all`, `accept_token`, `waiting`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2365`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2780`;
`packages/user/Tokens/client-plugin/src/plugin.rs:1318`; test
`packages/user/Tokens/client-plugin/tests/wallet.rs:1101`

##### `decline` (plugin method)

`decline(token: u32, creditor: String, tag: u64, memo: String) -> Receipt`

The receiver sends a waiting transfer back to its sender.

All of it goes to the sender's own balance, with the receiver's memo. No acceptance of the token
is added. The receipt's text is "Declined; <amount> <token> was sent back to @<creditor>".

- Arguments: as `accept`.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:111`).
- On chain: `transfer(token, {creditor, user, 1, tag}, {creditor, creditor, 0}, the whole amount,
  memo, data empty, 0, 0)`.
- Emits: the command events; then `history_changed`, `balance_changed` (where a figure of the line
  changed), `escrow_changed`.
- Refused when: as `accept`.
- See also: `accept`, `cancel`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2371`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2863`;
`packages/user/Tokens/client-plugin/src/plugin.rs:1318`

##### `cancel` (plugin method)

`cancel(token: u32, debitor: String, tag: u64, memo: String) -> Receipt`

The sender takes back a transfer that still waits for its receiver.

All of it returns to the user's balance. The receipt's text is "Cancelled; <amount> <token> is
back in your balance".

- Arguments: `token` the number of the token of the waiting transfer the user sent; `debitor` who it
  was sent to; `tag` the transfer's tag; `memo`
  what the user says with it, may be empty.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:112`).
- On chain: `transfer(token, {user, debitor, 1, tag}, {user, user, 0}, the whole amount, memo,
  data empty, 0, 0)`.
- Emits: the command events; then `history_changed`, `balance_changed`, `escrow_changed`.
- Refused when: as `accept`.
- See also: `send`, `decline`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2378`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2884`;
`packages/user/Tokens/client-plugin/src/plugin.rs:1318`

##### `accept_all` (plugin method)

`accept_all(token: u32) -> Receipt`

Accepts the transfers that wait for the user, in one transaction.

Taken are the rows the plugin holds (nothing is asked of the node), in the order `waiting` lists
them, that are sent to the user, are not frozen, and are of a token the user has accepted. At most
16 are taken (`ACCEPT_ALL_MOST`); the rest stay listed. A first payment of a token is never among
them: it is accepted by itself, with the token's terms. All transfers are applied or none: if the
chain refuses one, nothing is accepted and the failure is the chain's words. Each taken row is
marked `settling` until the events take it away; if the transaction is not applied the marks are
taken off. The receipt's text is "Accepted 3 transfers: 3.5000 psi, 3.00 alice.cat" (or "the first 16 of
20 transfers: ...").

- Arguments: `token` 0 for every token, else that token's rows only.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:113`).
- On chain: for each taken row `transfer(token, {sender, user, 1, tag}, {user, user, 0}, the whole
  amount, memo empty, data empty, 0, 0)`, in one transaction.
- Emits: `escrow_changed` for each token when the marks are put on; the command events;
  `escrow_changed` again for each token if the transaction was not applied; then the block's
  events.
- Refused when: not the own view; not signed in; nothing can be taken: `Nothing that waits for you
  can be accepted here now.` Waits for the first answer.
- See also: `accept_all_form`, `accept`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2399`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2968`;
`packages/user/Tokens/client-plugin/src/plugin.rs:1382`;
`packages/user/Tokens/client-plugin/src/ticket.rs:74`; tests
`packages/user/Tokens/client-plugin/tests/wallet.rs:4610`

##### `accept_all_form` (plugin method)

`accept_all_form(token: u32) -> Form`

The approval a view shows before it gives `accept_all`.

It is the form of the draft `accept-all`; its title names how many transfers and the total of each
token.

- Arguments: `token` as `accept_all`.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:114`).
- On chain: nothing.
- Emits: nothing.
- Refused when: not the own view.
- See also: `accept_all`, `form`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2405`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2657`

##### `burn` (plugin method)

`burn(token: u32, amount: String, memo: String) -> Receipt`

Destroys an amount of a token from the user's balance.

The amount goes to the token's retired address, which nothing leaves. The receipt's text is
"Burned <amount> <token>".

- Arguments: `token` the number of the token destroyed from the user's own balance; `amount` how
  much; `memo` may be empty.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:118`).
- On chain: `burn(token, amount, memo)`.
- Emits: the command events; then `history_changed`, `balance_changed`, `token_changed` (the
  token's retired total).
- Refused when: not the own view; not signed in; the memo rule; the token rule; the amount rule.
- See also: `take`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2440`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3677`

##### `set_token_state` (plugin method)

`set_token_state(token: u32, state: String) -> Receipt`

Sets what happens to what others send to the user's balance of a token.

`ask`: a payment waits until the user accepts or declines it. `accept`: it goes straight into the
balance. `reject`: nobody can send the user this token. The setting needs the user to have
accepted the token; the service refuses it otherwise.

- Arguments: `token` the number of a token the user has accepted, whose arrival setting is changed;
  `state` one of `ask`, `accept`, `reject`.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:119`).
- On chain: `setState(token, n)` with n 0 for ask, 1 for accept, 2 for reject.
- Emits: the command events; then `balance_changed` (the line's `state`).
- Refused when: not the own view; not signed in; another word: `a token's state is ask, accept or
  reject`; the token rule.
- See also: `accept_token`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2447`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3708`

##### `accept_token` (plugin method)

`accept_token(token: u32) -> Receipt`

The user accepts a token: agrees to its issuer's terms.

From then on the user has a balance of the token. It is done once and is not undone. The receipt's
text is "You accepted <token>: you hold a balance of it from now on".

- Arguments: `token` the number of the token whose issuer's terms the user accepts.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:120`).
- On chain: `accept(token)`.
- Emits: the command events; then `balance_changed` (`accepted` true).
- Refused when: not the own view; not signed in; the token rule.
- See also: `accept`, `acceptance_state`, `set_token_state`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2452`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3693`; test
`packages/user/Tokens/client-plugin/tests/wallet.rs:1101`

##### `transfer` (plugin method)

`transfer(token: u32, from: Address, to: Address, amount: String, memo: String) -> Receipt`

The one rule, for the wallet's own view: moves an amount from one address to another as the
signed-in user.

Whether the user may take from `from`, and what happens at `to`, is for the service to say. It is
how a row of `groups` withdraws from what somebody holds for the user, takes back what the user
holds for somebody, or releases it.

- Arguments: `token` the number of the token moved; `from` the address the funds leave; `to` the
  address they go to;
  `amount` how much; `memo` may be empty.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:149`).
- On chain: `transfer(token, from, to, amount, memo, data empty, flags 0, terms 0)`.
- Emits: the command events; then the block's events.
- Refused when: not the own view; not signed in; the memo rule; an address that is no address
  (`Query failed: not an address`, the account
  rule); the token rule; the amount rule.
- See also: `send`, `withdraw`, `deposit`, `take`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2665`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3340`

##### `create` (plugin method)

`create(precision: u8, max_issued: String) -> Receipt`

Makes a new token; the user is its issuer, for good.

It is `create_with` without the issuer's right to see all.

- Arguments: `precision` the decimal places, 0 to 8; `max_issued` the most that will ever exist,
  decimal text with those places, more than zero.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:122`).
- On chain: `create(precision, max_issued)`.
- Emits: the command events; then `issued_changed` (the new token is in `issued_tokens`),
  `token_changed`, `balance_changed`.
- Refused when: as `create_with`.
- See also: `create_with`, `create_named`, `create_proxied`, `mint`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2462`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3789`

##### `create_with` (plugin method)

`create_with(precision: u8, max_issued: String, issuer_sees_all: bool) -> Receipt`

Makes a new token, saying whether its issuer may read every balance and transfer of it.

That right is given when the token is created or never, and is never taken off.

- Arguments: `precision`, `max_issued` as `create`; `issuer_sees_all` the right.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:123`).
- On chain: with the right, `createWith(precision, max_issued, settings 24, may_proxy 0)`: the
  right (16) and the record of the token's transfers kept from the start (8), in the one action;
  without it, `create(precision, max_issued)`.
- Emits: as `create`.
- Refused when: not the own view; not signed in; more than 8 places: `A token may have at most 8
  decimal places`; the amount rule for `max_issued`.
- See also: `create`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2469`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3793`

##### `create_named` (plugin method)

`create_named(name: String, precision: u8, max_issued: String, issuer_sees_all: bool, may_proxy:
u8) -> Receipt`

Makes a new token with the name its issuer gives it.

The token is then called `<user>.<name>`, and `<name>` alone where the name is the user's own
account name. The name is there from the start and is never changed. A name is 1 to 18 small
letters, digits and hyphens, a letter first, with no two hyphens together; it must be unlike the
name of every other token the user issues. The plugin trims and lower-cases what was typed, so
capitals typed are read as small letters. It makes the name's 64-bit code itself
(`tokens_core::name::TokenName::parse`), because the service checks only that the number is not
0.

- Arguments: `name` the name as typed; `precision`, `max_issued`,
  `issuer_sees_all` as `create_with`; `may_proxy` as `create_proxied`, or 0 for a token that is
  never run by its issuer's contract. With `may_proxy` not 0 the issuer sees all whatever
  `issuer_sees_all` says.
- Caller: the wallet's own view (`OwnView`, `callers.rs:124`), signed in.
- On chain: `createNamed(precision, max_issued, settings, may_proxy, name)`, with
  `settings` 24 where the issuer sees all (the right, 16, and the record of the token's
  transfers kept from the start, 8), else 0.
- Emits: as `create`. The receipt says "<label> created with <n> decimals, at most <amount>".
- Refused when: not the own view; not signed in; a name of another form: `A token's name is 1 to
  18 letters, digits and hyphens, starting with a letter, with no two hyphens together.`; a name
  of that form whose code does not fit 64 bits: `That name is too long to store: a name is kept
  in 64 bits, and this one needs more. Try a shorter one.`; more than 8 places; a bit of
  `may_proxy` above 8: `what a token may route to its issuer is some of: transfers, who may hold
  it, set-up, balances`; the amount rule; the service's "the issuer has used this name before".
- See also: `set_issuer_name`, `create_proxied`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2464`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3724`;
`packages/user/Tokens/client-plugin/src/show.rs:93` (`issuer_token_name`)

##### `set_issuer_name` (plugin method)

`set_issuer_name(token: u32, name: String) -> Receipt`

The issuer names a token it created without a name. Once; never changed.

- Arguments: `token` the number of a token the user issues and has not named yet; `name` as
  `create_named`.
- Caller: the wallet's own view (`OwnView`, `callers.rs:125`), signed in.
- On chain: `setName(token, name)`.
- Emits: the command events; then `token_changed`. The receipt says "<old label> is now called
  <new label>".
- Refused when: not the own view; not signed in; the token rule; the name, with the two
  sentences of `create_named`; the service's "the token is named already" and "the issuer has a
  token of this name".
- See also: `create_named`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2469`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3780`

##### `create_proxied` (plugin method)

`create_proxied(precision: u8, max_issued: String, may_proxy: u8) -> Receipt`

Makes a new token that its issuer's own service may come to run.

"Proxying" means that a group of the token's actions asks the issuer's service first. `may_proxy`
names the groups the issuer may ever route there, as bits: 1 transfers, 2 who may hold it, 4
set-up (escrows and offers), 8 balances. It is given here or never. Such a token always lets its
issuer see all and keeps the issuer's rights to take, to freeze and to cancel.

- Arguments: `precision`, `max_issued` as `create`; `may_proxy` the groups, not 0.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:126`).
- On chain: `createWith(precision, max_issued, settings 16, may_proxy)`.
- Emits: as `create`.
- Refused when: not the own view; not signed in; more than 8 places; `may_proxy` 0 or with a bit
  above 8: `what a token may route to its issuer is some of: transfers, who may hold it, set-up,
  balances`; the amount rule.
- See also: `set_proxies`, `give_up_proxy`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2498`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3914`

##### `allow_holder` (plugin method)

`allow_holder(token: u32, account: String) -> Receipt`

The issuer approves an account in advance of its accepting the token.

The account may then accept without the issuer's contract being asked; `holder` then answers
`approved`.

- Arguments: `token` the number of a token the user issues; `account` the account approved before
  it accepts the token.
- Caller: the wallet's own view (`OwnView`, `callers.rs:127`), signed in. The service lets only
  the token's issuer.
- On chain: `allowHolder(token, account)`.
- Emits: the command events.
- Refused when: not the own view; not signed in; the account rule; the token rule; the service's
  "the token is open to all" once the token is open to all.
- See also: `deny_holder`, `forget_holder`, `holder`, `set_flag` (`approves-holders`).

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2486`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3961`

##### `deny_holder` (plugin method)

`deny_holder(token: u32, account: String) -> Receipt`

The issuer rejects an account in advance: it may not accept the token.

What the account already holds is not touched; `holder` then answers `rejected`.

- Arguments: `token` the number of a token the user issues; `account` the account rejected.
- Caller: the wallet's own view (`OwnView`, `callers.rs:128`), signed in. Issuer only.
- On chain: `denyHolder(token, account)`.
- Emits: the command events.
- Refused when: as `allow_holder`.
- See also: `allow_holder`, `forget_holder`, `freeze`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2491`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3965`

##### `forget_holder` (plugin method)

`forget_holder(token: u32, account: String) -> Receipt`

The issuer takes away what it recorded for an account; `holder` answers `none` from then on.

- Arguments: `token` the number of a token the user issues; `account` the account whose record
  goes.
- Caller: the wallet's own view (`OwnView`, `callers.rs:129`), signed in. Issuer only.
- On chain: `forgetHolder(token, account)`.
- Emits: the command events.
- Refused when: not the own view; not signed in; the account rule; the token rule. It is not
  refused for a token that is open to all.
- See also: `allow_holder`, `deny_holder`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2496`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3969`

##### `mint` (plugin method)

`mint(token: u32, amount: String, memo: String) -> Receipt`

The issuer issues an amount of its token into its own balance.

The amount comes out of what may still be issued (`max_issued` less `issued`).

- Arguments: `token` the number of a token the user issues, minted into the user's own balance;
  `amount` how much; `memo` may be empty.
- Caller: the wallet's own view, signed in. The service lets only the token's issuer. Class
  `OwnView` (`callers.rs:130`).
- On chain: `mint(token, amount, memo)`.
- Emits: the command events; then `history_changed`, `token_changed` (the issued total),
  `balance_changed`.
- Refused when: not the own view; not signed in; the memo rule; the token rule; the amount rule.
- See also: `create`, `burn`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2511`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4112`

##### `take` (plugin method)

`take(token: u32, from: Address, amount: String, memo: String, destroy: bool) -> Receipt`

The issuer transfers out of any address of its token, by its right.

This is what was called "recall". The amount is destroyed (it goes to the token's retired address)
or goes into the issuer's own balance. The service lets the issuer do it unless the token is
unrecallable.

- Arguments: `token` the number of a token the user issues (the issuer's right to take is used);
  `from` the address taken from; `amount` how much; `memo` may be
  empty; `destroy` true sends it to the retired address, false to the issuer's balance.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:131`).
- On chain: `transfer(token, from, to, amount, memo, data empty, 0, 0)` with `to` `{user, user,
  3}` (retired) where `destroy`, else `{user, user, 0}`.
- Emits: the command events; then the block's events.
- Refused when: not the own view; not signed in; the memo rule; an address that is no address (as
  `transfer`); the token rule; the amount rule.
- See also: `freeze`, `set_flag` (`unrecallable`).

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2519`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4135`; test
`packages/user/Tokens/client-plugin/tests/wallet.rs:3971`

##### `freeze` (plugin method)

`freeze(token: u32, address: Address, frozen: bool) -> Receipt`

The issuer freezes or unfreezes an address of its token.

While an address is frozen, nothing arrives there and nothing leaves, for everybody but the
issuer.

- Arguments: `token` the number of a token the user issues; `address` the address whose row is
  frozen or unfrozen; `frozen` true to freeze, false to unfreeze.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:132`).
- On chain: `freeze(token, address, frozen)`.
- Emits: the command events; then the block's events for the address's accounts.
- Refused when: not the own view; not signed in; an address that is no address; the token rule.
- See also: `take`, `set_flag` (`unfreezable`).

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2526`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4190`

##### `set_proxies` (plugin method)

`set_proxies(token: u32, proxies: u8) -> Receipt`

Sets which groups of the token's actions ask the issuer's service first from now on.

- Arguments: `token` the number of a token the user issues; `proxies` the groups as bits (1, 2, 4,
  8), within what the token
  may proxy; 0 for none.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:133`).
- On chain: `setProxies(token, proxies)`.
- Emits: the command events; then `token_changed`.
- Refused when: not the own view; not signed in; the token rule.
- See also: `create_proxied`, `give_up_proxy`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2531`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4001`

##### `give_up_proxy` (plugin method)

`give_up_proxy(token: u32, groups: u8) -> Receipt`

The issuer gives up, for good, the right to route these groups of actions to its service.

- Arguments: `token` the number of a token the user issues; `groups` the groups as bits.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:134`).
- On chain: `giveUpProxy(token, groups)`.
- Emits: the command events; then `token_changed`.
- Refused when: not the own view; not signed in; the token rule.
- See also: `set_proxies`, `set_flag` (`open-to-all`).

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2535`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4026`

##### `cancel_token` (plugin method)

`cancel_token(token: u32, days: u8) -> Receipt`

Cancels the issuance of a token, for good.

Nothing of the token moves again and holders lose what they held. What is stored of it can be
removed by the issuer at once, and by anyone after `days`.

- Arguments: `token` the number of a token the user issues, whose issuance is cancelled for good;
  `days` the deadline, 0 to 30.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:135`).
- On chain: `cancel(token, days)`.
- Emits: the command events; then `token_changed` (`cancelled`).
- Refused when: not the own view; not signed in; more than 30 days: `the deadline is 0 to 30
  days`; the token rule.
- See also: `sweep`, `set_flag` (`uncancellable`).

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2541`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4051`

##### `sweep` (plugin method)

`sweep(token: u32, rows: Vec<Address>, holders: Vec<String>, record: bool) -> Receipt`

Removes what is stored of a cancelled token.

It removes the rows at the addresses named, the records the issuer kept for the accounts named,
and, with `record`, the token's own record (once no funds of it are left). The plugin names no
offers: those are swept through the service's own action.

- Arguments: `token` the cancelled token; `rows` addresses whose rows to remove; `holders`
  accounts whose holder records to remove; `record` true to remove the token itself. Together 1 to
  32 things.
- Caller: the wallet's own view, signed in. The service lets the issuer, and anyone once the
  deadline has passed. Class `OwnView` (`callers.rs:136`).
- On chain: `sweep(token, rows, offers empty, holders, record)`.
- Emits: the command events; then the block's events; `issued_changed` when the token's record is
  removed.
- Refused when: not the own view; not signed in; none or more than 32 things: `one removal takes 1
  to 32 things`; an address that is no address; the account rule.
- See also: `cancel_token`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2550`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3957`

##### `set_flag` (plugin method)

`set_flag(token: u32, flag: String, enabled: bool) -> Receipt`

Sets one of a token's settings; clears the one that can be cleared.

| `flag` | Meaning when set | Action |
|---|---|---|
| `unrecallable` | the issuer cannot take | `setTokenConf(token, 1)` |
| `unfreezable` | the issuer cannot freeze | `setTokenConf(token, 2)` |
| `uncancellable` | the issuer cannot cancel | `setTokenConf(token, 4)` |
| `approves-holders` | the issuer chooses holders | `setProxies(token, proxies)` |
| `open-to-all` | anyone may accept, for good | `giveUpProxy(token, 2)` |

`setTokenConf` takes the setting's bit value. For `approves-holders` the plugin sends the
token's present `proxies` with the accept bit (2) set or cleared. Only `approves-holders` is ever
turned off: for each of the other four, `enabled` false is refused by the plugin and nothing is
sent.

- Arguments: `token` the number of a token the user issues; `flag` one of the five words; `enabled`
  set or clear.
- Caller: the wallet's own view (`OwnView`, `callers.rs:137`), signed in.
- On chain: one action, as in the table.
- Emits: the command events; then `token_changed`.
- Refused when: not the own view; not signed in; another word: `a token's flag is: unrecallable,
  unfreezable, uncancellable, approves-holders, open-to-all`; `enabled` false for any flag but
  `approves-holders`: `<flag> cannot be turned off again`; the token rule.
- See also: `set_proxies`, `give_up_proxy`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2553`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4094`

##### `set_history` (plugin method)

`set_history(token: u32, on: bool) -> Receipt`

Turns the record of every transfer of a token, kept for its issuer, on or off.

Only a token created to let its issuer see all can keep it. A token created with that right by
this plugin keeps it from the start. While it is on, every transfer of the token is also listed
for its issuer (`token_history`), at one more row of 23 bytes for each, paid by the transaction
that makes the transfer and not by the issuer. The list has the transfers made while it was on,
never the ones before; turning it off removes none, and the list is read only while it is on.

- Arguments: `token` the number of a token the user issues; `on` true to keep the record from now
  on, false to stop.
- Caller: the wallet's own view (`OwnView`, `callers.rs:138`), signed in.
- On chain: `setHistory(token, on)`.
- Emits: the command events; then `token_changed` and `issued_changed`, when the block's
  `TokenFlagsSet` has come. The receipt says "<label> keeps a record of every transfer of it from
  now on" or "<label> keeps no record of its transfers any more".
- Refused when: not the own view; not signed in; the token rule; the service's refusals (`only a
  token created to let its issuer see all keeps a history for its issuer`).
- See also: `token_history`, `create_with`, `create_named`.

##### `set_icon` (plugin method)

`set_icon(token: u32, image: Vec<u8>, mime: String) -> Receipt`

Sets the token's icon.

The image is stored in the content store (the Files app, `ipfs`), and the token is then given
the stored file's handle. Two transactions: the Files app's, then this plugin's.

1. The plugin checks the image: `image/png`, `image/jpeg` or `image/webp`, not empty, at most
   32 KiB (the size is the token service's limit too). It refuses, before anything is stored,
   where the user is not the token's issuer or the token is cancelled.
2. It asks the Files app's plugin whether the wallet may keep files for the user
   (`ipfs.apps.app_usage`). The first time it may not: the plugin asks for room
   (`app_request`, 1 MiB), the Files app asks the user once, and this call ends with the kind
   `needs-user` until they answer.
3. It writes the image into the wallet's folder of the user's own files, as
   `apps/tokens/icons/<token>` (`app_write "icons/<token>"`), in place of the image stored
   there before.
4. It sends `setIcon(token, the 36 bytes of the stored file's content id)`.
5. Where that is not applied, it puts the user's files back as they were: the image is taken
   out again (`app_remove`), or the image that was there before is written back. An outcome
   that is not known leaves the image.

The image is the user's file. If they delete it from their files, the token shows no icon. A
page asks for the image through its own host, at `/proxy/ipfs/ipfs/<content id text>`.

- Arguments: `token` the number of a token the user issues, which gets the icon; `image` the image's
  bytes, at most 32 KiB and not empty (in JSON
  the bytes are hex digits); `mime` one of `image/png`, `image/jpeg`, `image/webp`.
- Caller: the wallet's own view (`OwnView`, `callers.rs:139`), signed in.
- On chain: the Files app's write; then `setIcon(token, handle)`.
- Emits: the command events; then `token_changed` (`icon`). The receipt says "Icon set for
  <label> (<n> bytes)".
- Refused when: not the own view; not signed in; the token rule; `The icon is empty`; `An icon may
  be at most 32 KiB`; `An icon must be image/png, image/jpeg or image/webp, not <mime>`; `Only a
  token's issuer sets its icon: <token> is issued by @<issuer>.`; `<token> is cancelled: its icon
  cannot be changed.`; the Files app's own refusals.
- See also: `remove_icon`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2574`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4162`;
`packages/user/Tokens/plugin/src/logic.rs:117` (`check_icon`), `:130` (`icon_handle`)

##### `remove_icon` (plugin method)

`remove_icon(token: u32) -> Receipt`

Removes the token's icon.

Once `removeIcon` is applied, the image is taken out of the user's files too
(`apps/tokens/icons/<token>`), where the file there is still the image that was the icon;
another file there is left alone.

- Arguments: `token` the number of a token the user issues, whose icon is taken away.
- Caller: the wallet's own view (`OwnView`, `callers.rs:140`), signed in.
- On chain: `removeIcon(token)`.
- Emits: the command events; then `token_changed`.
- Refused when: not the own view; not signed in; the token rule.
- See also: `set_icon`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2578`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4198`

##### `sub_accounts` (plugin method)

`sub_accounts(page: Page) -> Connection<SubAccount>`

The user's sub-accounts, of every token.

A sub-account is an amount the user sets apart under a name. On the chain it is an escrow the user
holds for themself, `{user, user, 16 or 17, tag}`, where THE NAME IS THE TAG: the tag is the
64-bit code of the name, the same code a token's name has (1 to 18 characters `a`-`z`, `0`-`9`
and `-`, a letter first, no two hyphens together). So the name is read back from the ledger on
any device (`SubAccount.named` true); a row whose tag is no name's code, made by something other
than the wallet, is listed by its number (`named` false). The service has no list of these alone, so this is
`held_for_me` with the other rows left out: a page may be shorter than asked, or empty, and still
have a next page.

- Arguments: `page` as `held_for_me`.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:142`).
- On chain: nothing.
- Emits: nothing.
- Refused when: not the own view; not signed in; as `balances`.
- See also: `sub_accounts_of`, `create_sub_account`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2604`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3016`;
`packages/user/Tokens/client-plugin/src/plugin.rs:451`

##### `sub_accounts_of` (plugin method)

`sub_accounts_of(token: u32, page: Page) -> Connection<SubAccount>`

The user's sub-accounts of one token.

This is the service's own list of what the user holds for themself of the token, read at the node
a page at a time. A page is as long as asked while there are rows.

- Arguments: `token` the number of the token whose sub-accounts of the user are listed; `page` with
  `first` and `after`.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:143`).
- On chain: nothing; one query of the node.
- Emits: nothing.
- Refused when: not the own view; the page is not forward: ``a token's sub-accounts are read
  forward: `first` and `after` ``.
- See also: `sub_accounts`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2612`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3097`

##### `create_sub_account` (plugin method)

`create_sub_account(token: u32, name: String, amount: String, keep_when_empty: bool) -> Receipt`

Makes a sub-account and puts a first amount in it.

One transaction of two actions: the user's offer for the sub-account's type (set again each time;
it is the same offer), then the first deposit, which opens the escrow with those terms. Type 16
stays at 0 when emptied; type 17 is gone with its last unit. Both let the user take a part out;
neither takes a deposit from anybody else.

- Arguments: `token` the number of the token the sub-account holds; `name` the name, 1 to 18
  small letters, digits and hyphens, a letter first, no two hyphens together (what is typed is
  trimmed and lower-cased, so "Savings" is the sub-account "savings"); `amount` the first amount; `keep_when_empty` true for type 16, false for type 17.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:144`).
- On chain: `setOffer(token, kind, terms)` with kind 16 and terms 35 (1 + 2 + 32), or kind 17 and
  terms 3 (1 + 2); then `transfer(token, {user, user, 0}, {user, user, kind, tag}, amount, memo
  empty, data empty, 0, 0)`.
- Emits: the command events; then `history_changed`, `balance_changed`, `escrow_changed`.
- Refused when: not the own view; not signed in; the name cannot be a tag: `a sub-account's name:
  ` followed by `a name here is 1 to 18 lower-case letters, digits and hyphens, starting with a
  letter, with no two hyphens together (no capitals, spaces or other characters)` (`NOT_A_NAME`),
  or, for a name of that shape whose code needs more than 64 bits, `that name is too long to
  store: a name is kept in 64 bits, and this one needs more; try a shorter one`
  (`NAME_TOO_LONG`); the token rule; the amount rule.
- See also: `sub_deposit`, `sub_withdraw`, `set_offer`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2623`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3151`;
`packages/user/Tokens/client-plugin/api/src/lib.rs:381` (`name_refusal`), `:397` (`tag_of_name`),
`:449` (`typed_name`)

##### `sub_deposit` (plugin method)

`sub_deposit(token: u32, name: String, amount: String) -> Receipt`

Moves an amount from the user's balance into a sub-account.

The sub-account is found by its name: on the chain under the name's code as the tag; else from
what this device recorded when it made it (one emptied, and so gone from the chain).

- Arguments: `token` the number of the token moved from the user's balance into the sub-account;
  `name` the sub-account's name; `amount` how much.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:145`).
- On chain: `transfer(token, {user, user, 0}, {user, user, kind, tag}, amount, memo empty, data
  empty, 0, 0)`.
- Emits: the command events; then `history_changed`, `balance_changed`, `escrow_changed`.
- Refused when: not the own view; not signed in; the token rule; the amount rule; the name (as
  `create_sub_account`); no such sub-account: `you have no sub-account called <name>: make it
  first`.
- See also: `sub_withdraw`, `sub_move`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2630`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3214`;
`packages/user/Tokens/client-plugin/src/plugin.rs:536`

##### `sub_withdraw` (plugin method)

`sub_withdraw(token: u32, name: String, amount: String) -> Receipt`

Moves an amount from a sub-account back into the user's balance.

- Arguments: as `sub_deposit`.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:146`).
- On chain: `transfer(token, {user, user, kind, tag}, {user, user, 0}, amount, memo empty, data
  empty, 0, 0)`.
- Emits: as `sub_deposit`.
- Refused when: as `sub_deposit`.
- See also: `sub_deposit`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2635`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3239`

##### `sub_move` (plugin method)

`sub_move(token: u32, from: String, to: String, amount: String) -> Receipt`

Moves an amount from one of the user's sub-accounts to another.

- Arguments: `token` the number of the token moved between two of the user's sub-accounts; `from`
  the name of the one; `to` the name of the other; `amount`
  how much.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:147`).
- On chain: `transfer(token, {user, user, kind, tag}, {user, user, kind2, tag2}, amount, memo
  empty, data empty, 0, 0)`.
- Emits: the command events; then `history_changed`, `escrow_changed`.
- Refused when: as `sub_deposit`; the same one twice: `from a sub-account to itself is no
  movement`.
- See also: `sub_deposit`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2641`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3264`

##### `set_offer` (plugin method)

`set_offer(token: u32, kind: u8, terms: Option<u8>) -> Receipt`

Sets what the user, as a trustee, offers for escrows of one of their own types.

An offer is a trustee's standing terms for a type: a deposit by somebody else opens an escrow of
that type in the trustee's name, with the offer's terms. Terms are bits: 1 the trustee may
withdraw, 2 the beneficiary may withdraw, 4 somebody other than the two may deposit, 32 the row
stays when empty, 64 funds leave only as the whole amount.

- Arguments: `token` the number of the token the user offers to hold for others; `kind` the type, 16
  or more; `terms` the bits, or none to withdraw
  the offer.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:148`).
- On chain: `setOffer(token, kind, terms)`.
- Emits: the command events.
- Refused when: not the own view; not signed in; a type below 16: `a type of your own is 16 or
  more: the types below are the service's`; the token rule.
- See also: `set_up_escrow`, `create_sub_account`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2656`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3493`

##### `set_order` (plugin method)

`set_order(token: u32, address: Address, on: bool) -> Receipt`

Places or withdraws the user's own standing order on an address.

A standing order belongs to one party of an address (its trustee or its beneficiary). While it is
placed, every transfer out of that address emits an event that can be proven to another chain. It
moves nothing.

- Arguments: `token` the number of the token the address is in; `address` an address the user is the
  trustee or the beneficiary
  of; `on` true to place, false to withdraw.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:150`).
- On chain: `setOrder(token, address, on, terms none)`.
- Emits: the command events; then the block's events for the address.
- Refused when: not the own view; not signed in; an address that is no address; the token rule.
- See also: `set_up_escrow`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2672`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3568`

##### `set_up_escrow` (plugin method)

`set_up_escrow(token: u32, beneficiary: String, kind: u8, tag: u64, terms: EscrowTerms, order:
bool) -> Receipt`

A trustee sets an escrow up before it is funded.

The user, as the trustee, opens `{user, beneficiary, kind, tag}`, empty, on the terms given. The
service opens a row by the trustee's `setOrder`, so the row opens with the user's standing order.
Where no order is wanted it is withdrawn again in the same transaction; the row then stays only if
its terms keep it at zero.

- Arguments: `token` the number of the token the new escrow will hold; `beneficiary` the account the
  escrow is for; `kind` the type, 16
  or more; `tag` the tag, a number, 0 for none; `terms` who may withdraw, whether strangers may deposit,
  whether it is kept at zero, whether it leaves only whole; `order` true to keep the user's
  standing order on it.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:151`).
- On chain: `setOrder(token, {user, beneficiary, kind, tag}, true, terms)`; and where `order` is
  false, `setOrder(token, the same address, false, terms none)` after it.
- Emits: the command events; then `escrow_changed` for the token's rows the user holds.
- Refused when: not the own view; not signed in; `Query failed: <kind> is not a kind of your own:
  those are 16 and up`; an address that is no address; `Query failed: somebody has to be able to
  take the funds out: the trustee, the beneficiary, or both`; `Query failed: an empty escrow stays
  only if it is kept at zero or has your standing order: choose one`; the token rule.
- See also: `set_order`, `set_offer`, `deposit_for`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2689`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3421`;
`packages/user/Tokens/plugin/src/logic.rs:1145`; test
`packages/user/Tokens/client-plugin/tests/wallet.rs:3971`

##### `custody` (plugin method)

`custody(token: u32, custodian: String, kind: u8) -> CustodyTerms`

What a custodian would do with the user's deposit, and what it holds for the user now.

A custodian is an account that holds funds for others (an exchange, a bridge). The answer is about
the escrow without a tag that the custodian holds, or would hold, for the user under one of its
types: whether a deposit by the user would be taken, whether the user may take back what is held
and whether only all at once, whether the escrow exists, what it holds, whether it is frozen, and
the block the answer was read at (0 where the host gave no stamp). The terms are the escrow's own
where it exists, and otherwise the custodian's offer.

- Arguments: `token` the number of the token that would be deposited; `custodian` the custodian's
  account; `kind` its type, 16 or more.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:152`).
- On chain: nothing; one read at the node of three keys (the offer, the escrow, the token).
- Emits: nothing.
- Refused when: not the own view; not signed in; a type below 16: `Query failed: <kind> is not a
  kind a custodian holds deposits under`; the user as custodian: `Query failed: an account is not
  its own custodian`.
- See also: `deposit`, `withdraw`, `link`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2701`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3651`;
`packages/user/Tokens/plugin/src/logic.rs:338`; test
`packages/user/Tokens/client-plugin/tests/wallet.rs:2627`

##### `deposit` (plugin method)

`deposit(token: u32, custodian: String, kind: u8, amount: String, memo: String) -> Receipt`

Deposits from the user's balance into what a custodian holds for the user.

The destination is the escrow without a tag `{custodian, user, kind}`. The deposit states the
terms it expects: just before, the plugin reads the escrow's terms (else the custodian's offer),
which are what `custody` shows, and sends them with the transfer. The service refuses the transfer
if the terms are not those when it arrives. Nothing is stated (0) where the user is the custodian,
or the terms could not be read.

- Arguments: `token` the number of the token deposited from the user's balance; `custodian` the
  custodian's account; `kind` its type; `amount` how
  much; `memo` may be empty.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:116`).
- On chain: `transfer(token, {user, user, 0}, {custodian, user, kind}, amount, memo, data empty,
  flags 0, terms)`.
- Emits: the command events; then `history_changed`, `balance_changed`, `escrow_changed`.
- Refused when: not the own view; not signed in; the memo rule; the token rule; the amount rule;
  the account rule; a type below 16 with another account as custodian: `Query failed: <kind> is
  not a kind a custodian holds deposits under`.
- See also: `custody`, `deposit_for`, `withdraw`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2428`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3116`

##### `deposit_for` (plugin method)

`deposit_for(token: u32, custodian: String, beneficiary: String, kind: u8, amount: String, memo:
String) -> Receipt`

A deposit that another account, not the user, will own.

The amount goes from the user's balance to `{custodian, beneficiary, kind}`. No terms are stated.

- Arguments: `token` the number of the token deposited from the user's balance; `custodian` who will
  hold it; `beneficiary` who it is held for;
  `kind` the custodian's type; `amount` how much; `memo` may be empty.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:117`).
- On chain: `transfer(token, {user, user, 0}, {custodian, beneficiary, kind}, amount, memo, data
  empty, 0, 0)`.
- Emits: the command events; then `history_changed`, `balance_changed`, and `escrow_changed` where
  the user is a party of the escrow.
- Refused when: not the own view; not signed in; the memo rule; the token rule; the amount rule;
  the account rule for either account.
- See also: `deposit`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2435`;
`packages/user/Tokens/client-plugin/src/plugin.rs:3738`

##### `withdraw` (plugin method)

`withdraw(token: u32, custodian: String, kind: u8, tag: u64, amount: String) -> Receipt`

Takes an amount out of what a custodian holds for the user, into the user's balance.

Whether the user may take it out, and whether only whole, is the escrow's terms, which the service
checks. The receipt's text is "It is in your balance, <amount> <token> from @<custodian>".

- Arguments: `token` the number of the token taken back into the user's balance; `custodian` the
  escrow's trustee; `kind` its type; `tag` its tag,
  0 for the escrow without one; `amount` how much.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:115`).
- On chain: `transfer(token, {custodian, user, kind, tag}, {user, user, 0}, amount, memo empty,
  data empty, 0, 0)`.
- Emits: the command events; then `history_changed`, `balance_changed`, `escrow_changed`.
- Refused when: not the own view; not signed in; the token rule; the amount rule; the account rule.
- See also: `deposit`, `custody`, `held_for_me`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2409`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2904`

##### `watch` (plugin method)

`watch(token: u32, on: bool)`

Shows a token though the user holds none of it, or stops showing it.

The choice is kept on this device. No transaction.

- Arguments: `token` the number of a token to show (or stop showing) though the user holds none;
  `on` true to watch, false to stop.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:154`).
- On chain: nothing.
- Emits: where the plugin holds the wallet, its tables are written out again: `token_changed` for
  a token that came into them, then `synced`.
- Refused when: not the own view; with `on`, the token rule.
- See also: `token`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2709`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4464`;
`packages/user/Tokens/client-plugin/src/state.rs:1188`

##### `allow` (plugin method)

`allow(app: String, token: u32, each: String, total: String, days: u32)`

Gives an app a standing permission to take payments into its own balance.

The app may then take up to `each` in one payment and `total` in any `days` days, with `pay`,
without the user being asked. The permission is kept on this device only; the chain holds nothing
of it. Given again, the new limits replace the old, and what the app has taken stays counted. The
permission is the plugin's own row: nobody else keeps a note of it, and the host is told nothing.

- Arguments: `app` the app's account name; `token` the number of the token the app may take payment
  in; `each` the most one payment may be,
  more than zero; `total` the most in any `days` days, at least `each`; `days` 1 to 366.
- Caller: the wallet's own view, signed in. Class `OwnView` (`callers.rs:155`).
- On chain: nothing.
- Emits: `permission_changed(app, token)`.
- Refused when: not the own view; not signed in; the account rule; `app` is the wallet: `An app
  has no permission from itself`; the token rule; an amount that is not one (the amount rule's
  sentences, zero aside); limits that make no sense: `Not limits a permission can have: one
  payment more than nothing, the total at least one payment, over 1 to 366 days`; 64 permissions
  exist already: `Too many apps have a permission on this browser. Take one back first.`
- See also: `revoke`, `permissions`, `pay`, `request_permission`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2721`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4158`;
`packages/user/Tokens/client-plugin/src/plugin.rs:1180`; tests
`packages/user/Tokens/client-plugin/tests/standing_rows.rs:185`, `:208`

##### `revoke` (plugin method)

`revoke(app: String, token: u32)`

Takes back the permission `allow` gave an app for a token.

The row is removed and the views are told. Taking back what is not there succeeds. The permission
was the plugin's own row, so nobody else has anything to forget.

- Arguments: `app` the account name of the app whose permission is taken back; `token` the number of
  the token that permission was for.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:156`).
- On chain: nothing.
- Emits: `permission_changed(app, token)`.
- Refused when: not the own view.
- See also: `allow`, `give_up`, `revoke_payment`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2725`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4171`;
`packages/user/Tokens/client-plugin/src/plugin.rs:1251`; test
`packages/user/Tokens/client-plugin/tests/standing_rows.rs:338`

##### `payment_permissions` (plugin method)

`payment_permissions(page: Page) -> Connection<StandingPermission>`

The standing permissions given on payment requests.

Each is for one app, one token and one destination (`to`), given with `decide_standing` on a
payment request.

- Arguments: `page` the stretch of the list to return (`first` + `after`, or `last` + `before`; at
  most 100
  rows) of the device's table.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:157`).
- On chain: nothing.
- Emits: nothing.
- Refused when: not the own view.
- See also: `revoke_payment`, `permissions`, `decide_standing`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2734`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4949`

##### `revoke_payment` (plugin method)

`revoke_payment(app: String, token: u32, to: Address)`

Takes back a permission given on a payment request.

- Arguments: `app` the account name of the app whose permission is taken back; `token` the number of
  the token that permission was for; `to` the destination the permission is for.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:158`).
- On chain: nothing.
- Emits: `permission_changed(app, token)`.
- Refused when: not the own view; `to` is not an address: the account rule.
- See also: `payment_permissions`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2733`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4660`

##### `decisions` (plugin method)

`decisions(page: Page) -> Connection<Asking>`

What other apps asked of the wallet that the user decides.

Listed are the requests asked of the signed-in account: those that wait, and decisions the asking
app has not heard yet. A request found past its time is written down as `expired` by this read.

- Arguments: `page` the stretch of the list to return (`first` + `after`, or `last` + `before`; at
  most 100
  rows) of the device's table.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:159`).
- On chain: nothing.
- Emits: `decisions_changed` where a request was found expired.
- Refused when: not the own view.
- See also: `request`, `decide`, `decide_standing`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2744`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4835`;
`packages/user/Tokens/client-plugin/src/plugin.rs:739`

##### `request` (plugin method)

`request(id: String) -> Requested`

One request another app made, by its id: everything an approval screen shows.

The record says who asked (`asker` the app whose view started it, `sender` the app whose plugin
sent it; both are the host's stamps, never arguments), the account, the kind, and for a payment
the amount, the two addresses and the memo. `standing` is what the asker proposed while the
request is pending, and what the user gave once it is decided. `back` is given only once decided.
`first_time` says the user never approved anything on this device for this asker, sender and
destination.

- Arguments: `id` the request's id (32 hex digits).
- Caller: the wallet's own view only: the sender must be a view and the origin the wallet. Class
  `OwnView` (`callers.rs:160`).
- On chain: nothing.
- Emits: `decisions_changed` where the request was found expired.
- Refused when: any other caller, whatever the id: `a decision is given in the wallet's own view`.
  An id nothing can be shown under here (never asked, used, expired, withdrawn, another account's,
  nobody signed in): one failure of the kind `no-request`: `no-request: there is no such request
  to decide here`.
- See also: `decide`, `decide_standing`, `decisions`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2753`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4853`;
`packages/user/Tokens/client-plugin/src/plugin.rs:769`;
`packages/user/Tokens/client-plugin/src/plugin.rs:946`; test
`packages/user/Tokens/client-plugin/tests/payment.rs:426`

##### `decide` (plugin method)

`decide(id: String, allow: bool) -> Back`

The user's decision of a request, given in the wallet's own view.

What it does depends on the request's kind. A payment, or a request to accept a token, is approved
or declined exactly as asked; the approval is used up when the asking app asks again. A request
for a standing permission that is allowed gives the permission with the limits the app asked. A
request to read balances writes the user's answer down (either way) and removes the request. A
request is decided at most once. The answer is where the user goes back: a path on the asking
app's own origin, or empty where the host returns by itself.

- Arguments: `id` the request's id; `allow` true to approve, false to decline.
- Caller: as `request`. Class `OwnView` (`callers.rs:161`).
- On chain: nothing. The action is added later, when the asking app asks again.
- Emits: `decisions_changed`; `permission_changed` where a permission is given.
- Refused when: as `request`; decided already: `decided: that request was decided already`; for a
  permission, the refusals of `allow`.
- See also: `decide_standing`, `request_payment`, `request_read`, `accept_into`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2768`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4857`;
`packages/user/Tokens/client-plugin/src/plugin.rs:840`; test
`packages/user/Tokens/client-plugin/tests/payment.rs:532`

##### `decide_standing` (plugin method)

`decide_standing(id: String, each: String, total: String, days: u32) -> Back`

Approves a request and lets the asker do the like in future, within the user's limits.

The limits are the user's, whatever the app asked. For a request for a standing permission, the
permission is given to the asking app for that token. For a payment, this payment is approved as
asked, and a permission is given to the asking app for that token to that destination. Limits that
are refused decide nothing: the request still waits.

- Arguments: `id` the request's id; `each`, `total`, `days` the limits, as `allow`.
- Caller: as `request`. Class `OwnView` (`callers.rs:162`).
- On chain: nothing.
- Emits: `permission_changed`, `decisions_changed`.
- Refused when: as `decide`; a payment request that a plugin sent for another app's view:
  `<sender> sent this request for <asker>: a standing permission is given to the app you are in,
  so this one is approved once or declined`; a payment that is not from the user's balance: `a
  standing permission is for payments from your balance: this one is approved once or declined`;
  another kind of request: `that request is not for a standing permission`; the refusals of
  `allow` for the limits.
- See also: `decide`, `payment_permissions`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2783`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4891`;
`packages/user/Tokens/client-plugin/src/plugin.rs:1037`; test
`packages/user/Tokens/client-plugin/tests/payment.rs:854`

##### `readers` (plugin method)

`readers(page: Page) -> Connection<BalanceReader>`

The apps the user decided about reading their balances.

Each row is one app with the user's answer (`allowed` true or false). Only the signed-in user's
rows are listed.

- Arguments: `page` the stretch of the list to return (`first` + `after`, or `last` + `before`; at
  most 100
  rows) of the device's table.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:165`).
- On chain: nothing.
- Emits: nothing.
- Refused when: not the own view.
- See also: `forget_reader`, `request_read`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2797`;
`packages/user/Tokens/client-plugin/src/plugin.rs:5243`

##### `forget_reader` (plugin method)

`forget_reader(app: String)`

Forgets the user's answer about an app reading their balances.

The app reads nothing more. If it asks again, the user is asked again.

- Arguments: `app` the account name of the app whose grant to read balances is taken back.
- Caller: the wallet's own view. Class `OwnView` (`callers.rs:166`).
- On chain: nothing.
- Emits: `decisions_changed`.
- Refused when: not the own view.
- See also: `readers`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2801`;
`packages/user/Tokens/client-plugin/src/plugin.rs:5255`

#### Methods (c): API for other apps' client plugins

These are the methods another app's client plugin may call. They fall into four kinds: the read
grant (`request_read` and six reads under it); standing permissions and payments
(`request_permission`, `pay`, `my_permission`, `give_up`, `request_payment`, `accept_into`,
`cancel_request`); the two methods for the network's resource app (`refuel`, `first_fuel`); and
two helpers that check no caller (`to_units`, `to_decimal`). `card` (in group b) may also be
called by the landing page's plugin.


##### `request_read` (plugin method)

`request_read() -> String`

An app asks the user to let it read their balances, what waits for them to accept, and which
tokens they accepted or rejected.

This is the "read grant": one grant for a user and an app, decided once in the wallet's own view
and kept on this device. Once the user has decided, the answer is `granted` or `refused`, and
stays so without asking again until the wallet forgets it. Until then the call fails with the kind
`needs-user`: the plugin records the request, asks the host to bring the wallet's own view
forward, and the host delivers the call again when the user has decided.

- Arguments: none. Who asks is the host's stamp.
- Caller: another app's plugin, signed in, and only the app the user is in (not a plugin that app
  called on the way). Class `OtherApp` (`callers.rs:169`).
- On chain: nothing.
- Emits: `decisions_changed` when the request is recorded.
- Refused when: not another app's plugin; not signed in; the caller is not the app the user is in:
  `A payment is taken by the app the user is in, from the account its page showed`; not yet
  decided: `needs-user: tokens <id>: Wallet needs your OK: @<app> wants to read, on this device:
  your balances; what waits for you to accept; which tokens you have accepted or rejected.`
- See also: `decide`, `readers`, `balances_of_user`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2825`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4501`;
`packages/user/Tokens/client-plugin/src/plugin.rs:634`; test
`packages/user/Tokens/client-plugin/tests/wallet.rs:1876`

##### `acceptance` (plugin method)

`acceptance(token: u32) -> String`

Whether the user has accepted a token, for an app with the read grant.

`none`: not accepted. `accepted`: accepted. `rejected`: accepted, and now set to reject. What the
issuer recorded for the user is not said.

- Arguments: `token` the number of the token asked about: has the signed-in user accepted it.
- Caller: another app's plugin with the read grant, signed in. Class `OtherApp` (`callers.rs:170`).
- On chain: nothing; one query of the node.
- Emits: nothing.
- Refused when: not another app's plugin; not signed in; no grant: a failure of the kind
  `not-granted`: `not-granted: you have not let <app> read your balances and accepted tokens: it
  asks with request_read`.
- See also: `acceptances`, `request_read`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2832`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4533`;
`packages/user/Tokens/client-plugin/src/plugin.rs:1422`

##### `acceptances` (plugin method)

`acceptances(page: Page) -> Connection<AcceptanceOf>`

The tokens the user has accepted, each `accepted` or `rejected`.

From the wallet's tables, so as far as the user's first hundred lines go. Lines of tokens the user
has not accepted are left out, so a page may be shorter than asked.

- Arguments: `page` the stretch of the list to return (`first` + `after`, or `last` + `before`; at
  most 100
  rows).
- Caller: another app's plugin with the read grant, signed in. Class `OtherApp` (`callers.rs:171`).
- On chain: nothing.
- Emits: nothing.
- Refused when: the page rule; as `acceptance`. Waits for the first answer.
- See also: `acceptance`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2839`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4538`

##### `balances_of_user` (plugin method)

`balances_of_user(page: Page) -> Connection<UserBalance>`

The user's own balances, for an app with the read grant.

Each row has the token's number, its label, its places and the amount the user can spend. What others
hold for the user is not in them.

- Arguments: `page` the stretch of the list to return (`first` + `after`, or `last` + `before`; at
  most 100
  rows) of the wallet's tables (the user's first hundred lines).
- Caller: another app's plugin with the read grant, signed in. Class `OtherApp` (`callers.rs:172`).
- On chain: nothing.
- Emits: nothing.
- Refused when: the page rule; as `acceptance`. Waits for the first answer.
- See also: `balance_of_user`, `sources_of_user`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2845`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4653`

##### `issued_by_user` (plugin method)

`issued_by_user(page: Page) -> Connection<TokenInfo>`

The tokens the user created, for an app with the read grant.

For a page that offers a choice among the user's tokens instead of a number to type.

- Arguments: `page` as `issued_tokens`.
- Caller: another app's plugin with the read grant, signed in. Class `OtherApp` (`callers.rs:173`).
- On chain: nothing.
- Emits: nothing.
- Refused when: the page rule; as `acceptance`.
- See also: `issued_tokens`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2853`;
`packages/user/Tokens/client-plugin/src/plugin.rs:2251`

##### `balance_of_user` (plugin method)

`balance_of_user(token: u32) -> OneBalance`

One of the user's balances, by its token, for an app with the read grant.

`units` is the amount in the smallest unit; `text` the same as decimal text. From the tables where
the token is there; otherwise one read of the node by the record's key. Where the user has no
record of the token the answer is 0. `waiting` is what waits for the user to accept of the token
(see `OneBalance`), from the wallet's tables alone.

- Arguments: `token` the number of the token whose balance of the signed-in user is asked.
- Caller: another app's plugin with the read grant, signed in. Class `OtherApp` (`callers.rs:174`).
- On chain: nothing.
- Emits: nothing.
- Refused when: as `acceptance`; the token rule.
- See also: `balances_of_user`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2859`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4560`

##### `sources_of_user` (plugin method)

`sources_of_user(token: u32) -> Vec<Source>`

Where a token of the user's can be paid from, for an app with the read grant.

First the user's own balance (also when it is 0). Then the user's sub-accounts of the token. Then
what others hold for the user that the user may take out (not frozen, not empty), limited to what
the calling app may ask about: what the calling app itself holds for the user, and what an account
holds for the user under a type below 16. What another app holds for the user is not listed.
`from` of a row is what the app names in `request_payment`.

- Arguments: `token` the number of the token the user might pay with.
- Caller: another app's plugin with the read grant, signed in. Class `OtherApp` (`callers.rs:175`).
- On chain: nothing.
- Emits: nothing.
- Refused when: as `acceptance`; the token rule.
- See also: `request_payment`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2872`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4581`; test
`packages/user/Tokens/client-plugin/tests/wallet.rs:1459`

##### `pay` (plugin method)

`pay(token: u32, amount: String, memo: String, expected_user: String) -> Receipt`

An app takes a payment into its own balance under its standing permission.

Nobody is asked: the permission is the check. The payment must be within both limits: at most
`each`, and within what is left of `total` for now. It is counted before its transaction is sent,
and stays counted whatever becomes of the transaction, so a payment that fails still uses up its
part. The host submits it without asking the user. The receipt has no `text`.

- Arguments: `token` the number of the token the calling app is paid in; `amount` how much; `memo`
  may be empty, and is kept with the
  payment in the permission's list; `expected_user` the account the app's page showed when the
  payment was asked for.
- Caller: another app's plugin, signed in; the caller must be the app the user is in, and the
  signed-in account must be `expected_user`. Class `OtherApp` (`callers.rs:177`).
- On chain: `transfer(token, {user, user, 0}, {app, app, 0}, amount, memo, data empty, 0, 0)`.
- Emits: `permission_changed(app, token)` when the payment is counted; the command events.
- Refused when: not another app's plugin; not signed in; not the app the user is in, or another
  account than `expected_user`: `A payment is taken by the app the user is in, from the account
  its page showed`; no permission: `<app> has no permission to take payments in this token. It
  asks for one at the wallet.`; the memo rule; the token rule; the amount rule; `One payment may
  be at most <each>`; `More than is left of what the app may take for now: <left>`; two payments
  counted at once: `another payment was being counted: ask again`.
- See also: `request_permission`, `my_permission`, `allow`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2888`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4673`;
`packages/user/Tokens/plugin/src/standing.rs:149`; test
`packages/user/Tokens/client-plugin/tests/payment.rs:1014`

##### `my_permission` (plugin method)

`my_permission(token: u32) -> Option<StandingPermission>`

The calling app's own permission for a token, if it has one.

It is the permission `pay` takes under, with its limits, what was taken and what is left now.

- Arguments: `token` the number of the token the calling app's permission is for.
- Caller: another app's plugin. Class `OtherApp` (`callers.rs:178`).
- On chain: nothing.
- Emits: nothing.
- Refused when: not another app's plugin; and, where the app has a permission recorded for a
  number that is no token, `There is no token <id>`.
- See also: `pay`, `give_up`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2891`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4735`

##### `give_up` (plugin method)

`give_up(token: u32)`

The calling app gives up its permissions for a token.

Removed are the permission `pay` takes under and those the app has for a destination, of this
token.

- Arguments: `token` the number of the token the calling app gives its permission up for.
- Caller: another app's plugin. Class `OtherApp` (`callers.rs:179`).
- On chain: nothing.
- Emits: `permission_changed(app, token)`.
- Refused when: not another app's plugin.
- See also: `my_permission`, `revoke`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2892`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4431`; test
`packages/user/Tokens/client-plugin/tests/standing_rows.rs:361`

##### `request_permission` (plugin method)

`request_permission(token: u32, each: String, total: String, days: u32) -> bool`

An app asks the user for a standing permission.

The limits named are a proposal; the user sets the limits of what is given. Until the user has
decided, the call fails with the kind `needs-user`, and is delivered again after the decision.
Then it answers true (given) or false (declined), once; the app reads what was given with
`my_permission`. After a decline the same app is answered false for that token, without asking,
until this instance of the plugin ends or the user takes a permission of it back.

- Arguments: `token` the number of the token the calling app asks to be paid in; `each`, `total`,
  `days` the proposed limits, as `allow`.
- Caller: another app's plugin, signed in, and only the app the user is in. Class `OtherApp`
  (`callers.rs:180`).
- On chain: nothing.
- Emits: `decisions_changed` when the request is recorded and when its answer is heard.
- Refused when: not another app's plugin; not signed in; not the app the user is in: `A payment is
  taken by the app the user is in, from the account its page showed`; the token rule; limits that
  could not be given (as `allow`), before the user is asked; not yet decided: `needs-user: tokens
  <id>: Wallet needs your OK: @<app> wants whether it may take payments.`
- See also: `decide`, `decide_standing`, `pay`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2908`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4772`

##### `request_payment` (plugin method)

`request_payment(token: u32, amount: String, from: Address, to: Address, memo: String,
standing: Option<Limits>, back: String) -> bool`

An app asks the wallet to add a payment of the user's tokens to a transaction the app is building.

The plugin works in this order. (1) If this very request was decided since it was asked: approved,
the approval is used up and the wallet adds its action to the caller's transaction and answers true; declined, it
answers false, once. "This very request" means the same sender, asker, user, token, amount,
addresses, memo and proposed permission; `back` is not part of it. (2) If a standing permission
for this app, token and destination covers it (the asker is the sender, the source is the user's
balance, the amount is within the limits), the payment is counted as `pay` counts, the action is
added, and the answer is true. (3) Otherwise the request is recorded for 900 seconds, the host is
asked to bring the wallet's own view forward, and the call fails with the kind `needs-user` and
the request's id; the app asks again, the same, when the user is back. Nothing is submitted here:
the caller submits its transaction.

- The transaction: the one the caller's plugin has open when it asks (no handle is passed; with none open the call fails).
- Arguments: `token` the number of the token
  the payment is in; `amount` how
  much; `from` the source, an address whose beneficiary is the user (all members empty: the user's
  own balance); `to` the destination, any address; `memo` at most 80 bytes; `standing` proposed
  limits for doing the like in future without asking, or none; `back` where the user returns after
  deciding: a path on the asking app's own origin that begins with one `/`, at most 512
  characters, or empty.
- Caller: another app's plugin, signed in. Class `OtherApp` (`callers.rs:182`).
- On chain: the wallet adds `transfer(token, from, to, amount, memo, data empty, 0, 0)` to the caller's transaction.
- Emits: `decisions_changed` when a request is recorded, used up or found run out;
  `permission_changed` when a payment is counted under a permission.
- Refused when: not another app's plugin; not signed in; the token rule; the amount rule; an
  address with a tag and no type, before the user is asked: `Query failed: not an address`; `from`
  is not the user's: `a payment is of the user's own tokens: its source is the user's balance, or
  what somebody holds for the user`; `from` equals `to`: `from an address to itself is no
  payment`; out of what another app holds: `<sender> may ask to take your tokens out of what it
  holds for you, not out of what <trustee> holds for you`; out of the sender's holding to anywhere
  but the user's balance: `out of what <sender> holds for you, it may ask only to bring your
  tokens into your own balance`; that with `standing`: `a standing permission to bring your tokens
  home is not given yet: each time is asked`; the memo rule; `back`: `where to return is a path on
  <asker>'s own pages (it begins with one /), at most 512 characters`; `standing` asked by a
  plugin for another app's view: `A payment is taken by the app the user is in, from the account
  its page showed`; limits that could not be given; eight requests of the app wait already:
  `<sender> has 8 requests waiting for <user> in the wallet already: no more are taken until those
  are decided or run out`; not yet decided: `needs-user: tokens <id>: Wallet needs your OK:
  @<sender> wants to move <amount> <token>.`
- See also: `request`, `decide`, `decide_standing`, `sources_of_user`, `cancel_request`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2940`;
`packages/user/Tokens/client-plugin/src/plugin.rs:4987`; tests
`packages/user/Tokens/client-plugin/tests/payment.rs:362`

##### `accept_into` (plugin method)

`accept_into(token: u32, back: String) -> String`

An app asks the wallet to add the user's acceptance of a token to a transaction the app is
building.

Accepting makes the user a holder of the token, so the user decides, once per token. The answer is
`held` (the user has accepted the token already; nothing is added and nobody is asked), `added`
(the user approved this request and the wallet added its action to the caller's transaction), or `declined` (for this
request only). Until the user has decided, the call fails with the kind `needs-user`, as
`request_payment`. The request waits 900 seconds.

- The transaction: as `request_payment`'s.
- Arguments: `token` the number of the token the user
  is asked to accept; `back` as
  `request_payment`.
- Caller: another app's plugin, signed in. Class `OtherApp` (`callers.rs:185`).
- On chain: the wallet adds `accept(token)` to the caller's transaction.
- Emits: `decisions_changed` when the request is recorded or used up.
- Refused when: not another app's plugin; not signed in; the token rule; `back` (as
  `request_payment`); the user has rejected the token: `you have rejected <token>: nothing asks
  you to hold it again. You can accept it yourself in your wallet.`; eight requests wait already
  (as `request_payment`); not yet decided: `needs-user: tokens <id>: Wallet needs your OK:
  @<sender> wants to have you hold <token>.`
- See also: `accept_token`, `decide`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2963`;
`packages/user/Tokens/client-plugin/src/plugin.rs:5343`; test
`packages/user/Tokens/client-plugin/tests/wallet.rs:1719`

##### `cancel_request` (plugin method)

`cancel_request(id: String)`

The app that asked withdraws its own request that still waits.

The request's state becomes `overtaken`; it can no longer be allowed.

- Arguments: `id` the request's id.
- Caller: the plugin of the app that asked; signed in. Class `OtherApp` (`callers.rs:164`).
- On chain: nothing.
- Emits: `decisions_changed`.
- Refused when: not another app's plugin; not signed in; not that app's request, or no such
  request: `not-the-asker: only the app that asked withdraws a request, and this is not one of
  yours`; past its time: `expired: that request was not decided in time`; decided or withdrawn:
  `decided: that request is not waiting any more`.
- See also: `request_payment`, `request_permission`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2793`;
`packages/user/Tokens/client-plugin/src/plugin.rs:5206`; test
`packages/user/Tokens/client-plugin/tests/wallet.rs:2447`

##### `refuel` (plugin method)

`refuel(token: u32, at_most_units: String, memo: String) -> String`

The app of the service that bills adds a deposit into the user's fuel to a transaction.

"Fuel" is what the service the network names as billing holds for an account to pay for its
transactions. The deposit is at most `at_most_units` and no more than the user has, so a refill
the user cannot afford in full never fails the transaction it travels with. The answer is how
much was added, in the smallest unit, as digits; "0" means nothing was added. Nobody is asked.

Which service bills is the network's to say: it is `transact`'s own setting, and the wallet asks
the chain at each call (the query `billingService`). The wallet names no account. On a network
that names `fuel`, the app `fuel` is answered and the base's `vserver` is refused; where the
network names none, every caller is refused.

- The transaction: the one the billing service's plugin was asked into (its own, or the client's for a purchase of fuel).
- Arguments: `token` the token fuel is bought with;
  `at_most_units` the most to add, in the smallest unit, as digits; `memo` may be empty.
- Caller: the plugin of the app of the service the network names as billing only; signed in.
  Class `OtherApp` (`callers.rs:188`).
- On chain: the wallet adds `transfer(token, {user, user, 0}, {the caller, user, fuel kind}, units,
  memo, data empty, 0, 0)` to that transaction. The fuel kind is `virtual_server::KIND_FUEL` (a `Kind`).
- Emits: nothing.
- Refused when: not another app's plugin; another app than the service that bills: `fuel is
  refilled by the service that bills on this network only`; the network names no billing service:
  `no service bills on this network: there is no fuel to refill`; the network did not answer
  which service bills (the read failed, or its answer does not say): `the network did not answer
  which service bills: fuel is not refilled`, which is never taken to mean that nobody bills;
  not signed in; `at_most_units` is not digits: `an amount in the smallest unit is digits`; the
  token rule; the memo rule.
- See also: `first_fuel`, `deposit`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2978`;
`packages/user/Tokens/client-plugin/src/plugin.rs:5273`

##### `first_fuel` (plugin method)

`first_fuel(token: u32) -> String`

The first fuel the signed-in account was given, for the app of the service that bills.

It is the oldest movement into what the billing service holds for the account, read from the
history log: the account's history of the token is asked oldest first, one page
(`history(user, tokenId, first: 100)`), and the first entry of it that is into the fuel
address is taken. The answer is the amount in the token's smallest unit, as digits; empty
where none is found: the log keeps an entry 18 months, and an account whose first fuel is
not among its first 100 entries of the token is answered none. The address is the billing service's own (it is its trustee), so
its plugin is answered whichever page began the chain of calls, with no grant: the read is made
with the calling app as the trustee.

- Arguments: `token` the token fuel is bought with.
- Caller: the plugin of the app of the service the network names as billing only (asked of the
  chain at each call, as `refuel`); signed in. Class `OwnData` (`callers.rs:192`).
- On chain: nothing; two queries of the node (which service bills, then the history).
- Emits: nothing.
- Refused when: not another app's plugin; another app than the service that bills: `an account's
  first fuel is told to the service that bills on this network only`; the network names no
  billing service: `no service bills on this network: there is no first fuel to tell`; the
  network did not answer which service bills: `the network did not answer which service bills:
  an account's first fuel is not told`; not signed in; `token` 0: `Query failed: an account's
  fuel is of one token`.
- See also: `refuel`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2986`;
`packages/user/Tokens/client-plugin/src/plugin.rs:5012`;
`packages/user/Tokens/plugin/src/logic.rs:1025`

##### `held_by_app` (plugin method)

`held_by_app(token: u32, page: Page) -> Connection<Held>`

What the asking app itself holds for the signed-in account in one token.

The rows are the addresses whose trustee is the app whose plugin asks and whose beneficiary is
the signed-in account (a deposit with an exchange, a bridge's holding, an escrow the app keeps),
each with its kind, its tag and its amount, in the order kind, tag. A transfer that still waits
is not among them. Whose rows is not an argument: it is the sender the broker stamps on the call,
and the node is asked for that trustee's rows alone. So there is no way to ask this about another
app's holdings, or about the person's own balance: those are read under the person's grant
(`request_read`, `balances_of_user`, `sources_of_user`).

- Arguments: `token` the one token asked about (there is no token 0, and nothing is answered for
  it); `page` forward only: `first` rows after `after` (the `end_cursor` of the page before).
- Caller: another app's plugin, about its own account's rows, with no grant and no question, and
  whichever page began the chain of calls; signed in. Class `OwnData` (`callers.rs:195`).
- On chain: nothing; one query of the node.
- Emits: nothing.
- Refused when: not another app's plugin: `the wallet's `held_by_app` tells an app's plugin what
  that app's own account holds: it is for another app's plugin to ask`; nobody signed in (the
  kind `not-signed-in`); a page that is not forward: ``what an app holds is read forward: `first`
  and `after` ``.
- See also: `first_fuel`, `balances_of_user`, `sources_of_user`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:3009`;
`packages/user/Tokens/client-plugin/src/plugin.rs:5031`;
`packages/user/Tokens/client-plugin/src/callers.rs`

##### `to_units` (plugin method)

`to_units(token: u32, amount: String) -> u64`

An amount of a token in the token's smallest unit.

Zero is an amount here.

- Arguments: `token` the number of the token whose precision is applied; `amount` decimal text.
- Caller: anyone: the answer is public. Class `Anyone` (`callers.rs:183`).
- On chain: nothing.
- Emits: nothing.
- Refused when: the token rule; not an amount: the amount rule's sentences (not `Enter more than
  zero.`).
- See also: `to_decimal`, `amount_typed`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2943`;
`packages/user/Tokens/client-plugin/src/plugin.rs:5262`

##### `to_decimal` (plugin method)

`to_decimal(token: u32, units: u64) -> String`

A count of a token's smallest unit as decimal text with the token's places.

- Arguments: `token` the number of the token whose precision is applied; `units` the count.
- Caller: anyone: the answer is public. Class `Anyone` (`callers.rs:184`).
- On chain: nothing.
- Emits: nothing.
- Refused when: the token rule.
- See also: `to_units`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2946`;
`packages/user/Tokens/client-plugin/src/plugin.rs:5266`

#### Events (what a view receives)

The plugin sends every event to all of its own views and to nobody else. An event says that
something changed; most carry little, and the view reads again what it shows.

**Order of events.** The plugin brings its tables up to a block in one step (the first answer, or
one message of a block's events). The events of one step come in this order: `history_changed` (if
the wallet took a movement that names the user); `token_changed` for each token that is new or
changed; `balance_changed` for each line that is new or changed, then for each line that is gone;
`escrow_changed` for each token whose waiting transfers or held rows changed; and `synced(block)`,
the last event of the step about its block. Where the step changed the liveness's state,
`liveness_changed` follows `synced`. The `notice`s of the events a step applies are sent before
that step: at most 64 of them, and then one that counts the rest. A step that changes nothing
sends only `synced`.

**The most of a step.** A step says at most 64 single events of a kind (`events::MAX_OF_A_KIND`,
`packages/user/Tokens/client-plugin/api/src/lib.rs`). Where the details of more than 64 tokens
changed in one step, `many_tokens_changed` is sent once in the place of the `token_changed`
events and none of those is sent; `many_balances_changed` in the same way for more than 64 lines
that changed or went (the two are counted together), and `many_escrows_changed` for more than 64
tokens whose waiting transfers or held rows changed. Each kind is counted for itself: a step may
send `many_balances_changed` and two `token_changed`. `issued_changed` is sent at most once in a
step. So a step sends at most 196 events (`events::MOST_OF_A_STEP`: three kinds at 64, and
`issued_changed`, `history_changed`, `synced` and `liveness_changed` once each), whatever
changed. The reason: whoever carries the events to a view may refuse to begin more than a set
number for one view at a time, and an event that is not carried is not sent again. Not counted in
that figure, because they are sent before the step: the `notice`s of the events the step applies,
at most 64 and then one that counts the rest (65); and the `issued_changed` for a token the user
created and the one for a token that was removed. With those, what is sent for one message of a
block's events is at most 263 events (`events::MOST_OF_AN_UPDATE`: 65 + 2 + 196). Not counted in
either figure, because it is sent after the step and apart from it: the `issued_changed` of the
node's read of the tokens the user issues. That read is a task of its own, started after each
answer of the wallet's query and again after such a read that failed or was answered from before
its block; it sends `issued_changed` once where it changed the list. The code gives no order for
`issued_changed`, `request_changed`, `permission_changed`, `decisions_changed` and
`liveness_changed` relative to these, except that `liveness_changed`, when a step causes it,
follows that step's `synced`. A node may send a block's events in several messages; each message
is one step.

| Event | Means | A view should |
|---|---|---|
| `synced` | tables current as of a block | redraw the block and counts |
| `stale` | not kept current; reading again | say so; keep showing |
| `answered` | a snapshot; no events now | say "not live" |
| `balance_changed` | one line changed or went | replace or drop the line |
| `many_balances_changed` | more than 64 lines changed or went in one step | read the lines again |
| `escrow_changed` | a token's waiting or held rows changed | read those lists again |
| `many_escrows_changed` | the waiting or held rows of more than 64 tokens changed in one step | read those lists again |
| `token_changed` | a token's details changed | replace the details |
| `many_tokens_changed` | the details of more than 64 tokens changed in one step | read the details it holds again |
| `request_changed` | a command's row was written | update the list of commands |
| `issued_changed` | the user's issued tokens changed | read `issued_tokens` again |
| `history_changed` | a movement was taken | read the history page again |
| `permission_changed` | a standing permission changed | read the permissions again |
| `decisions_changed` | requests to decide changed | read `decisions` again |
| `notice` | something to tell the user | show it on the frame |
| `liveness_changed` | the liveness state changed | show the new line |

##### `synced` (plugin event)

`synced(block: u32)`

The tables are current as of this block.

Emitted at the end of every step: after the first answer, after every message of a block's events
(also one that changed nothing for the user), and after `watch` changed the tables. Every change
of the step was told before it.

- Fields: `block` the block the tables are current as of.
- A view should: read `summary` (and `home`) again and redraw; it may now trust rows it read after
  the events of this step.
- Ordering: last of its step; only `liveness_changed` follows it there, where the step changed
  the liveness's state.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:4051`;
`packages/user/Tokens/client-plugin/src/state.rs:886`; test `events_change_the_tables_and_say_so`,
`packages/user/Tokens/client-plugin/tests/wallet.rs:189`

##### `stale` (plugin event)

`stale(reason: String)`

The tables are no longer kept current; they are being read again.

Emitted when the subscription ends for a reason other than "the node has no place": the connection
was lost, the chain switched forks, the client read too slowly, an event took more than the wallet
held, or the node refused the wallet's query. The plugin subscribes again at once; the host
answers when the node is reachable. What the tables hold is still answered by the reads.

- Fields: `reason` the node's or the host's words.
- A view should: say that what it shows may be out of date (`summary().status` is `stale` or
  `failed`), and keep showing it.
- Ordering: followed by `liveness_changed` where the liveness state changed. After the new first
  answer comes a normal step, with `history_changed` in it.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:3014`;
`packages/user/Tokens/client-plugin/src/state.rs:973`; test
`packages/user/Tokens/client-plugin/tests/wallet.rs:280`

##### `answered` (plugin event)

`answered(block: u32, reason: String)`

The wallet was read at a block, and the node sends no events now.

Emitted when the subscription ends with the kind `no-place` after it was answered: the node is at
its limit of subscribers. What is shown is a snapshot until the node has a place; the host asks
again later.

- Fields: `block` the block the snapshot is of; `reason` the node's word.
- A view should: show what it has and say that it is not live.
- Ordering: none given beyond `liveness_changed` following where the state changed.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:3052`;
`packages/user/Tokens/client-plugin/src/state.rs:973`

##### `balance_changed` (plugin event)

`balance_changed(balance: BalanceLine)`

One of the user's lines appeared, changed or went.

Emitted in a step for each line of `balances` that is new or different: the amount to spend, the
totals held for the user or by the user, the arrival setting, frozen, accepted. For a line that is
gone the event carries the line with all three amounts "0". That is so for up to 64 lines of a
step (`events::MAX_OF_A_KIND`, changed and gone counted together): in a step of more, none is
sent and `many_balances_changed` is, once.

- Fields: `balance` the line as it is now, with its token's details.
- A view should: replace the line for `balance.token.id`, or drop it where all three amounts are
  zero; ask `groups` again if it shows that token's screen.
- Ordering: after the step's `token_changed`, before its `escrow_changed`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:4059`;
`packages/user/Tokens/client-plugin/src/state.rs:850`; test `events_change_the_tables_and_say_so`,
`packages/user/Tokens/client-plugin/tests/wallet.rs:189`

##### `many_balances_changed` (plugin event)

`many_balances_changed()`

More than 64 of the user's lines appeared, changed or went in one step.

Emitted once in a step in which more lines of `balances` are new, different or gone than the
most of a kind (64, `events::MAX_OF_A_KIND`; the lines that changed and the lines that went are
counted together). No `balance_changed` is sent in that step. Up to 64, each line is sent as
`balance_changed` and this event is not.

- Fields: none. The event names no line.
- A view should: read again what it shows of the balances, with the calls it read them with at
  its start (`balances`, `figures`, `accounts`, and `groups` for the token whose screen it
  shows). A view that keeps lines from `balance_changed` drops what it keeps and reads.
- Ordering: where the step's `balance_changed` events would be: after its `token_changed`, before
  its `escrow_changed`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:4065`;
`packages/user/Tokens/client-plugin/src/state.rs:847`; tests
`more_balances_than_the_most_in_one_block_are_one_event_and_the_other_kinds_are_said_one_by_one`
and `lines_that_went_are_counted_with_lines_that_changed`,
`packages/user/Tokens/client-plugin/tests/wallet.rs:6955`, `:7015`

##### `escrow_changed` (plugin event)

`escrow_changed(token_id: u32)`

A waiting transfer or an escrow of this token appeared, changed or went.

Emitted in a step once for each token whose rows of `waiting` or `held_for_me` changed, for up to
64 tokens of a step (`events::MAX_OF_A_KIND`): in a step of more, none is sent and
`many_escrows_changed` is, once. Also emitted by `accept_all`, outside a step: when it marks rows
as `settling`, and when it takes the marks off because the transaction was not applied.

- Fields: `token_id` the number of the token in which an escrow or waiting transfer of the user
  changed. The event does not say which row.
- A view should: read `waiting` (or `waiting_rows`), `held_for_me`, `sub_accounts` and, for that
  token's screen, `groups` again.
- Ordering: in a step, after `balance_changed` and before `synced`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:4071`;
`packages/user/Tokens/client-plugin/src/state.rs:873`;
`packages/user/Tokens/client-plugin/src/state.rs:1456`

##### `many_escrows_changed` (plugin event)

`many_escrows_changed()`

Waiting transfers or escrows of more than 64 tokens appeared, changed or went in one step.

Emitted once in a step in which the rows of `waiting` or `held_for_me` changed for more tokens
than the most of a kind (64, `events::MAX_OF_A_KIND`). No `escrow_changed` is sent in that step.
Up to 64 tokens, each is sent as `escrow_changed` and this event is not. (`accept_all`, outside a
step, sends `escrow_changed` for each token of its rows, whatever their number: its rows are of
one page, at most 100.)

- Fields: none. The event names no token.
- A view should: read `waiting` (or `waiting_rows`), `held_for_me`, `sub_accounts` and, for the
  token whose screen it shows, `groups` again: what it does for `escrow_changed`, for every token.
- Ordering: where the step's `escrow_changed` events would be: after its balances, before
  `synced`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:4077`;
`packages/user/Tokens/client-plugin/src/state.rs:870`; test
`escrows_of_more_tokens_than_the_most_in_one_block_are_one_event`,
`packages/user/Tokens/client-plugin/tests/wallet.rs:7048`

##### `token_changed` (plugin event)

`token_changed(token: TokenInfo)`

The details of a token the wallet mentions appeared or changed.

Emitted in a step for each token whose details are new to the tables or different: totals (after a
mint or a burn), name, icon, a setting, the proxies, cancelled. That is so for up to 64 tokens of
a step (`events::MAX_OF_A_KIND`): in a step of more, none is sent and `many_tokens_changed` is,
once. No event is sent for a token that leaves the tables.

- Fields: `token` the details as they are now.
- A view should: replace what it holds of that token.
- Ordering: after the step's `history_changed`, before its `balance_changed`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:4081`;
`packages/user/Tokens/client-plugin/src/state.rs:841`

##### `many_tokens_changed` (plugin event)

`many_tokens_changed()`

The details of more than 64 tokens the wallet mentions appeared or changed in one step.

Emitted once in a step in which the details of more tokens are new to the tables or different
than the most of a kind (64, `events::MAX_OF_A_KIND`): the first answer of a wallet of more than
64 tokens is such a step. No `token_changed` is sent in that step. Up to 64, each token is sent
as `token_changed` and this event is not.

- Fields: none. The event carries no token's details.
- A view should: read again the details it holds (`token` for the token whose screen it shows)
  and the lists that show a token's name or icon.
- Ordering: where the step's `token_changed` events would be: after its `history_changed`, before
  its balances.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:4087`;
`packages/user/Tokens/client-plugin/src/state.rs:838`; test
`the_first_answer_says_each_token_and_each_balance_up_to_the_most_of_a_kind_and_one_event_a_kind_past_it`,
`packages/user/Tokens/client-plugin/tests/wallet.rs:6903`

##### `request_changed` (plugin event)

`request_changed(request: Request)`

A command was recorded, or its outcome is known.

Emitted twice for every command: when the request is recorded (`status` `asked`), and when the
host answered (`confirmed` with the transaction's id, or `failed` with `error` and `kind`).

- Fields: `request` the row as it is now.
- A view should: update its list of commands; the reply to the command itself carries the receipt
  or the failure.
- Ordering: the first comes before the transaction is handed to the host; the second before the
  command's reply.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:3031`;
`packages/user/Tokens/client-plugin/src/state.rs:1259`;
`packages/user/Tokens/client-plugin/src/state.rs:1283`; test
`packages/user/Tokens/client-plugin/tests/wallet.rs:321`

##### `issued_changed` (plugin event)

`issued_changed()`

The tokens the user issues changed, or one's details did.

Emitted when the service said the user created a token and it was put into the list; when a token
of the list was removed from the chain; when the details of a token in the list changed (once in a
step, with every changed row written, however many changed); and when the list was read from the
node and differs.

- Fields: none.
- A view should: read `issued_tokens` again.
- Ordering: none given.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:3035`;
`packages/user/Tokens/client-plugin/src/state.rs:1445`;
`packages/user/Tokens/client-plugin/src/state.rs:1427`;
`packages/user/Tokens/client-plugin/src/state.rs:1327`;
`packages/user/Tokens/client-plugin/src/state.rs:742`

##### `history_changed` (plugin event)

`history_changed(since: u32, moves: u32)`

The wallet took a movement that names the user, or was read anew.

Emitted in a step when the pair (`since`, `moves`) changed. It is not sent with the very first
answer. A change of a figure alone (a setting, a freeze) does not send it.

- Fields: `since` the block the wallet was read at; `moves` how many movements that name the user
  it has taken since then.
- A view should: read again the page of history it shows.
- Ordering: first of its step.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:3041`;
`packages/user/Tokens/client-plugin/src/state.rs:742`; test
`packages/user/Tokens/client-plugin/tests/wallet.rs:280`

##### `permission_changed` (plugin event)

`permission_changed(app: String, token_id: u32)`

A standing permission was given, changed, used or taken back.

Emitted by `allow`, `decide` and `decide_standing` (given or changed; a second time if the host
refused and the table was put back), by `pay` and `request_payment` (a payment was counted), and
by `revoke`, `revoke_payment` and `give_up` (taken back).

- Fields: `app` the app the permission is of; `token_id` the number of the token that permission is
  for.
- A view should: read `permissions` and `payment_permissions` again.
- Ordering: none given.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:3044`;
`packages/user/Tokens/client-plugin/src/state.rs:1409`;
`packages/user/Tokens/client-plugin/src/plugin.rs:1180`

##### `decisions_changed` (plugin event)

`decisions_changed()`

What waits for the user's decision changed.

Emitted when another app's request is recorded, decided, withdrawn, used up by its asker, removed
because it ran out, or found expired; and when `forget_reader` forgot an answer.

- Fields: none.
- A view should: read `decisions` again; an approval screen left open reads its `request` again
  and may find it gone ("decided elsewhere").
- Ordering: none given.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:3048`;
`packages/user/Tokens/client-plugin/src/state.rs:288`;
`packages/user/Tokens/client-plugin/src/plugin.rs:634`;
`packages/user/Tokens/client-plugin/src/plugin.rs:739`

##### `notice` (plugin event)

`notice(text: String)`

Something the user would want to know of even when the wallet is not in front.

Emitted for the events of a step before they are applied, only for what somebody else did that
concerns the user: a payment sent to the user that waits ("bob sent you 5.0000 psi"), a payment
received ("You received 2.5000 psi from bob"), a payment of the user's accepted ("carol accepted
1.0000 psi"), a custodian holding more for the user or taking from what it held, and the issuer
taking from an address of the user's. Where the movement has a memo the text is "<sentence>:
<memo>".

At most 64 notices (`events::MAX_OF_A_KIND`) are sent for one message of a block's events, in the
order the events have. Where the events gave more, one more `notice` follows them and counts
those that were not sent: "586 more transfers: the history has them", or for one "1 more
transfer: the history has it". That one is written to be read by itself, because a client may
keep only the newest notice (the terminal's frame does), and it names no block, because the
count is of one message's events and a block's events may come in several. Every notice is of a
transfer the user is a party of, and `history` lists each of those.

- Fields: `text` the sentence.
- A view should: nothing; the host shows it on its frame when the wallet is in the background. It
  changes nothing a view shows.
- Ordering: before the step that applies the same events.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:4129`;
`packages/user/Tokens/client-plugin/src/state.rs:1042`;
`packages/user/Tokens/plugin/src/logic.rs:2032`; tests
`events_change_the_tables_and_say_so` and
`the_notices_of_a_block_are_said_up_to_the_most_and_one_more_counts_the_rest`,
`packages/user/Tokens/client-plugin/tests/wallet.rs:189`, `:7192`

##### `liveness_changed` (plugin event)

`liveness_changed(liveness: Liveness)`

The liveness changed its state.

Emitted when the state (`starting`, `live`, `silent`, `ended`, `snapshot`, `failed`) is not the
one the views were last told: after a step, after `stale` or `answered`, and when nothing was
heard for more than 5 seconds while live. It is not sent for every block.

- Fields: `liveness` the new line, as `liveness()` answers it.
- A view should: show the new label and sentence.
- Ordering: after the event that caused it.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:3062`;
`packages/user/Tokens/client-plugin/src/state.rs:429`;
`packages/user/Tokens/client-plugin/src/state.rs:457`; test
`packages/user/Tokens/client-plugin/tests/wallet.rs:3878`

#### Validators, signers and similar modules

None found. The client plugin signs nothing and verifies no signature: it hands actions to the
host, which signs and sends. Searched: the words `signer`, `validator`, `verify-` and `AuthSig` in
every file of `packages/user/Tokens` that is not documentation (the one match is a benchmark,
`packages/user/Tokens/test/src/TransferBench.cpp`); the dependencies in
`packages/user/Tokens/client-plugin/Cargo.toml`; and the modules of
`packages/user/Tokens/client-plugin/src/` (`faults`, `pages`, `picture`, `plugin`, `show`,
`state`, `ticket`). The only module of a similar kind is `faults.rs`: faults a test turns on,
compiled only with the feature `audit-faults`, which the file says no shipped build has. Whether
the package's build (`CMakeLists.txt`) puts any other module into the client was not read line by
line.



### 4.5 Other modules the package ships

Besides the service `tokens`, its query service `tokens+1` and the client plugin, the
package `Tokens` contains:

| Module | What it is | Public? |
|---|---|---|
| `terms-service/` (service `terms`) | A page server for an issuer that is a plain account: the issuer registers `terms` as the server of its host, and its host then answers `/token/<name or number>/terms` (the token's own name: `/token/psi/terms` on the host of `psi`, `/token/usd-savings/terms` on the host of `mybank`). It stores nothing and decides nothing | Yes, as an HTTP page |
| `terms/` (crate `tokens-terms`) | The terms page itself: the token's settings in words (read with `getToken`), the issuer's own text from its site, and Accept and Reject buttons. An issuer with a service answers its host's requests with `tokens_terms::serve` | Yes, as a library for issuers |
| `core/` (crate `tokens-core`) | The rules, the events and the view, with no dependency on the chain. The service, the plugin and the tests all bind to it | Internal |
| `test-issuers/` | Example issuer services used by tests (an allow-list, a fee, own books, a hostile one) | Test only |
| `cli-view/` | A terminal view of the wallet, over the client plugin | A view |
| `plugin/` | The earlier browser plugin; parts of its logic are included by the client plugin | Being replaced |
| `include/services/user/*.hpp` | The C++ declaration of the service's actions, for C++ callers | Yes |

**Validators and signers.** The package ships no transaction signer and no signature or
proof verifier. Signing is the supervisor's and the account's authorization service's.
Proofs of merkle events are built and checked by the `merkle` package. The only validation
the service does of foreign data is that a transfer's `data` is well-formed pjson
(`psio::pjson::lazy::validate`, `service/src/chain.rs:452`). What was searched: the
package's `Cargo.toml` files and source directories for sign, verify, validate.

Source: `Cargo.toml:15`, `terms-service/src/lib.rs:1`, `terms/src/lib.rs:1`, `README.md`
("Layout")

### 4.6 Types of the service

Every named type that appears in the actions and the events of the service. Types of the
query schema are with the queries; types of the client plugin are with the client plugin.

#### Address

Where funds of one token are: who keeps them, for whom, under which type and tag.

Used by: `transfer`, `baseTransfer`, `issuerEvent`, `setOrder`, `baseSetOrder`, `freeze`,
`getEscrow`, `baseGetEscrow`, `readAs`, `canReceive`, `sweep`; the issuer's handlers.

| Member | Type | Meaning |
|---|---|---|
| `trustee` | `AccountNumber` | The account that keeps the funds |
| `beneficiary` | `AccountNumber` | The account the funds are kept for |
| `kind` | `Kind` | The address type: 0 none, 1 waiting, 2 unissued, 3 retired, 16-255 the trustee's own. 4-15 refused |
| `tag` | `Tag` | One 64-bit number that tells apart addresses of the same accounts and kind; 0 for none. Needs a kind other than 0 |

Fixed and final (`definition_will_not_change`): 25 bytes in PSSZ, with nothing before or
between its members (trustee 8, beneficiary 8, kind 1, tag 8, each little-endian); in a list
each takes exactly its 25 bytes. No member is ever added.

Text form in comments and notes: `trustee.beneficiary[.kind[.tag]]`. Helpers in the Rust
declaration: `Address::own(account)`, `Address::held(trustee, beneficiary, kind)` and
`Address::tagged(trustee, beneficiary, kind, tag)` (`kind`: a `Kind`, or the byte a service
declared its own as; `tag`: a `Tag` or a `u64`). The full
rules are in [Address](#24-address) and [Address type (`kind`)](#25-address-type-kind).

Source: `service/src/lib.rs:59`, `rust/psibase/src/services/tokens.rs:55`; tests
`service/src/tests.rs:3914`, `rust/psibase/src/services/tokens.rs:1576`

#### Tag

The tag of an address: one 64-bit number that tells apart several addresses of one trustee,
beneficiary and kind.

Used by: `Address.tag`; the merkle event `proven`; the query scalar `Tag`.

| Part | Type | Meaning |
|---|---|---|
| (the value) | u64 | The trustee's own number; 0 (`Tag::NONE`) is "no tag", and there is no other "none" |

| Form | What it is |
|---|---|
| PSSZ, pql | 8 bytes, little-endian |
| A key | 8 bytes, big-endian |
| JSON, GraphQL text | Its decimal digits in a string, always (`"0"`, `"17293822569102704647"`); read from such a string only. Never hex, never a name. (A node that does not know this scalar's text form writes the bare number) |

Functions: `Tag::NONE`, `value()`, `is_none()`, `Tag::of_name(text) -> Option<Tag>` (the tag
that is the 64-bit code of a name, the coder of a token's name; usable in a constant),
`name() -> Option<String>` (the name the tag is the code of; nothing for 0 and for a number
that is no name's code), and `From<u64>` both ways. The token service gives a tag no meaning;
the one tag it makes itself is that of a transfer that waits. See
[The tag](#27-the-tag-its-data-type-and-who-writes-it).

Source: `rust/psibase/src/services/tokens.rs:155`; tests
`rust/psibase/src/services/tokens.rs:1614`, `:1648`

#### Escrow

What is at one address, as `getEscrow` answers it: the row. Despite the name it describes
any address, an own balance included.

Used by: `getEscrow`, `baseGetEscrow`, `readAs`; returned by the issuer's `onRead`.

| Member | Type | Meaning |
|---|---|---|
| `amount` | `Quantity` | What is there, in the smallest unit; 0 where there is no row |
| `terms` | `Terms` | The row's terms. 0 where there is no row; for a token with proxied reads it is whatever the issuer's `onRead` answered, which may be 0 |
| `orders` | `Orders` | The row's orders: 1 trustee's standing order, 2 beneficiary's, 4 frozen |
| `exists` | bool | Whether a row is stored at the address at all. An escrow kept at zero exists; an address nobody opened does not |

Special answers: no row `{0, 0, 0, false}`; the unissued address of a token
`{max_issued - issued, 1, 0, true}`; its retired address `{retired, 4, 0, true}`.

Source: `service/src/lib.rs:162`, `core/src/ledger.rs:271`

#### Seq

`psibase::services::tokens::Seq(pub u64)`: a transfer's number, and every other log
entry's. One value of the chain's sequence (`psibase::get_sequence`), given to the
transfer by the token service. Unique for the life of the chain; a later entry has a larger
one. Never 0: `Seq::NONE` (0) is "no number", which a transfer action returns where the
token's issuer's service did the transfer in the built-in's place.

| Form | |
|---|---|
| Binary (PSSZ, pql) | 8 bytes, little-endian |
| In a key | 8 bytes, big-endian, so that keys are in the order things happened |
| Text (JSON, GraphQL written as text) | Its decimal digits in a string, always (every number is above 2^53) |

Functions: `Seq::NONE`, `value()`, `is_none()`, `seconds()` (the time of the entry's block
in whole seconds since 1970: the number's high 32 bits; give the low half no meaning),
`tag()` (the tag of the address a transfer of this number waits at: the number itself),
and `From<u64>` both ways.

Returned by `transfer`, `baseTransfer`, `mint`, `burn` and `issuerEvent`. Read back with
the query service's `transfer`, `transfers`, `transfersOf` and `transfersIn`.

Source: `rust/psibase/src/services/tokens.rs` (`Seq`), `core/src/log.rs`

#### TokenRow

A token as `getToken` answers it: its record and its supply totals.

| Member | Type | Meaning |
|---|---|---|
| `id` | u32 | The token's number |
| `precision` | u8 | Decimal places shown, 0 to 8 |
| `flags` | `TokenSettings` | The token's settings: 1 unrecallable, 2 unfreezable, 4 uncancellable, 8 the issuer keeps a history, 16 the issuer sees all |
| `proxies` | `Proxies` | The groups of actions that ask the issuer's service now: 1 transfer, 2 accept, 4 set-up, 8 read |
| `may_proxy` | `Proxies` | The groups the issuer may still come to proxy. 0: never proxied |
| `issuer` | `AccountNumber` | The account that created the token, for good |
| `issued` | u64 | Everything ever minted, in the smallest unit, less what the sweeping of a cancelled token removed |
| `retired` | u64 | Everything ever burned |
| `max_issued` | u64 | The most that may ever be issued |
| `cancelled` | u32 | 0: live. Else the time (seconds since 1970) from which anyone may sweep |

In circulation: `issued - retired`. Still to be issued: `max_issued - issued`. The token's
public totals (transfers, volume, holders) are not in this type; the query `tokenStats`
answers them. Its name and its icon are not in it either: `getName` answers the name, and
the icon is read by query (`Token.icon`).

Source: `service/src/tables.rs:118`, `rust/psibase/src/services/tokens.rs:201`,
`service/src/lib.rs:1338`

#### TokenName

The name a token's issuer gave it: one 64-bit number, the code of a text of at most 18
characters `a`-`z`, `0`-`9` and `-`, a letter first, with no two hyphens together.

Used by: `setName`, `createNamed`, `getNamed`; a member of `IssuerName` and of the event
`NameSet`; the query scalar `TokenName`.

| Part | Type | Meaning |
|---|---|---|
| `value` | u64 | The code of the name's text. 0 is no name; the service refuses it and every number that is no text's exact code ("not a token name") |

| Form | What it is |
|---|---|
| PSSZ (an action, a row, an event) | 8 bytes, the number, little-endian |
| A key | 8 bytes, big-endian |
| JSON, GraphQL text | The name's text (`"usd-savings"`). Text that is no name is not a value and is refused |
| pql | Its 8 bytes |

Functions: `TokenName::from_exact(text) -> Option<TokenName>` (a text's exact code, or
nothing; usable in a constant), `TokenName::new(u64)`, `.text() -> Option<String>` (nothing
for a number that is no name's code), and `Display`.

The coder is `psio::compress_name::name_to_number`. It is not the coder of an account's
name: the same text is a different number as an `AccountNumber`. The service does not check
that a number is a text's code; a token named with one that is not is shown as unnamed. See
[Token](#21-token) for the display rule (`label`).

Source: `rust/psibase/src/services/token_types/name.rs:33`, `core/src/name.rs:35`; tests
`rust/psibase/src/services/token_types/name.rs:119`, `service/src/tests.rs:3797`

#### IssuerName

A token's whole name as `getName` answers it: its issuer, and the name the issuer gave it.

| Member | Type | Meaning |
|---|---|---|
| `issuer` | `AccountNumber` | The token's issuer |
| `name` | `TokenName` | The name the issuer gave the token |

Fixed and final: 16 bytes in PSSZ, the issuer's number and then the name's. Shown as
`issuer.name`, and as the name alone where the name's text is the issuer's account name.
(The event `NameSet` carries the name without the issuer.)

Source: `rust/psibase/src/services/tokens.rs:271`; test
`rust/psibase/src/services/tokens.rs:1253`

#### ContentId and PackageHandle

The handle of a file in the content store (the Files app, `ipfs`): the 36 bytes of its
content id. A token's icon is one.

`PackageHandle` (`psibase::PackageHandle`) is the 36 bytes themselves, and is what `setIcon`
takes, what `IconTable` stores and what `IconSet` carries: the version (1), the codec (0x55
a file of one chunk, 0x70 a file of several), the hash's code (0x12, sha2-256), its length
(0x20), and the 32 bytes of the hash. `ContentId`
(`psibase::services::token_types::ContentId { bytes: PackageHandle }`) is the same bytes as
a query answers them:

| Form | What it is |
|---|---|
| PSSZ, pql | The 36 bytes, and nothing else |
| JSON, GraphQL text | The content id's text: 59 characters, `b` and then base32 in lower case. Text that is no content id is not a value |

The file is at `https://ipfs.<network>/ipfs/<text>`, the content store's own door by id;
the stored bytes are sent as `application/octet-stream`. A page asks for it through its own
host, at `/proxy/ipfs/ipfs/<text>`; a script or the command line reads it from the Files
app's host directly.

Source: `rust/psibase/src/services/token_types/content_id.rs:31`, `core/src/lib.rs:49`
(`Handle`); test `rust/psibase/src/services/token_types/content_id.rs:80`

#### OfferKey

The key of one offer of a token, as `sweep` takes it.

| Member | Type | Meaning |
|---|---|---|
| `trustee` | `AccountNumber` | The account that made the offer |
| `kind` | `Kind` | The address type the offer is for: 0, or 16 to 255 |

Fixed and final: 9 bytes in PSSZ, the trustee's number and then the kind.

Source: `rust/psibase/src/services/tokens.rs:292`

#### Quantity

An amount of a token: a whole number of the token's smallest unit, 64 bits, unsigned.

| Member | Type | Meaning |
|---|---|---|
| `value` | u64 | The amount as a count of the token's smallest unit. 0 is a valid amount in an answer and is refused as the amount of a movement |

It carries no precision: the token's `precision` says where the decimal point goes when it
is shown. Largest value: 18,446,744,073,709,551,615.

Source: `rust/psibase/src/services/token_types/quantity.rs:35`

#### Precision

The number of decimal places of a token, 0 to 8.

One number. A value above 8 is not a `Precision`.

Source: `rust/psibase/src/services/token_types/precision.rs:24`, `core/src/lib.rs:52`

#### Memo

Text for people attached to a transfer: UTF-8, at most 80 bytes; may be empty.

Source: `rust/psibase/src/memo.rs:31`, `core/src/lib.rs:47`

#### AccountNumber

An account of the chain, as the 64-bit number the chain uses for its name. The number 0 is
no account. A sub-account `name+N` has `N` in the lowest byte of its number.

Source: `core/src/lib.rs:32`, `core/src/lib.rs:36`

#### State

What an account does with deposits by others into its own balance of one token.

| Value | Name | Meaning |
|---|---|---|
| 0 | `Ask` | They wait until the account takes them. The default |
| 1 | `Accept` | They land, unless the sender asked to wait |
| 2 | `Reject` | They are refused |

Taken by `setState`; carried by `StateSet`. Stored as bits 4 (accept) and 16 (reject) of the
own balance's terms. Constants: `STATE_ASK`, `STATE_ACCEPT`, `STATE_REJECT`.

Source: `core/src/lib.rs:156`

#### Holder (the `holder` byte)

What a token's issuer recorded for an account before it accepts the token.

| Value | Meaning |
|---|---|
| 0 | Nothing recorded |
| 1 | Approved |
| 2 | Rejected |

Recorded by `allowHolder` (1) and `denyHolder` (2), taken away by `forgetHolder` (0);
carried by `HolderSet`; answered by the query `holder`. No action takes the byte as an
argument. Constants: `HOLDER_NONE`, `HOLDER_APPROVED`, `HOLDER_REJECTED`.

Source: `core/src/lib.rs:280`, `rust/psibase/src/services/tokens.rs:652`

#### Answer of `canReceive`

| Value | Constant | Meaning |
|---|---|---|
| 0 | `RECEIVE_FAILS` | The transfer would be refused on arriving |
| 1 | `RECEIVE_LANDS` | The funds would be at `to` at once |
| 2 | `RECEIVE_WAITS` | The funds would wait under the sender |

Source: `core/src/actions.rs:897`

#### The named bytes

Each byte of the interface that has a meaning has a named type in the service's schema and
in the SDK (`psibase::services::tokens`). Each is a transparent byte: one byte in every
binary format and in a key, a number in JSON and in a GraphQL answer. `From<u8>` and
`Into<u8>` convert. The bit types have `|`, `&`, `has(bits)` (every bit), `any(bits)`,
`with`, `without`, `is_empty`, `bits()` and the constant `NONE` (0).

Source: `rust/psibase/src/services/tokens.rs:303` (`named_byte`), `:343` (`named_bits`); test
`service/src/tests.rs:4617`

#### Kind

The address type (`Address.kind`, `OfferKey.kind`; `setOffer`, `getOffer`, `baseSetOffer`,
`onSetOffer`). Not a set of bits: a number.

| Value | Constant | Meaning |
|---|---|---|
| 0 | `Kind::NONE` | No type. `{a, a, 0}` with no tag is a's own balance; with two accounts, an escrow with no type |
| 1 | `Kind::WAITING` | The temporary escrow of a transfer that waits for its receiver. Made only by such a transfer; never accepted as a destination |
| 2 | `Kind::UNISSUED` | `{issuer, issuer, 2}`: what the issuer may still mint. Not a stored row |
| 3 | `Kind::RETIRED` | `{issuer, issuer, 3}`: what was destroyed. Not a stored row |
| 4 to 15 | (none; `is_reserved()`) | Reserved; refused as an address ("not an address") |
| 16 to 255 | from `Kind::FIRST_FREE` (16); `Kind::own(n)` is 16 + n; `is_trustees()` | The trustee's own numbers. The token service gives these no meaning |

`Kind::name()` gives the `KindName` of the four values the token service owns, nothing for
the others.

Source: `rust/psibase/src/services/tokens.rs:415`, `core/src/lib.rs:66`

#### KindName

The four address types the token service owns, by name: the values 0 to 3 of `Kind`. A kind
is an open byte, so it cannot be this enum; this is what a reader is told beside the byte
(the query service's `AddressRow.kindName`, null for a trustee's kind).

| Number | Variant | In JSON and GraphQL |
|---|---|---|
| 0 | `None` | `"none"` |
| 1 | `Waiting` | `"waiting"` |
| 2 | `Unissued` | `"unissued"` |
| 3 | `Retired` | `"retired"` |

Its number in PSSZ and in a key; its name in JSON and in GraphQL. Any other number is
refused wherever one is read.

Source: `rust/psibase/src/services/tokens.rs:490`

#### TransferFlags

A transfer's flags (`transfer`, `baseTransfer`, `onTransfer`; the `flags` of the transfer
event).

| Bit | Constant | Meaning |
|---|---|---|
| 1 | `TransferFlags::PROVE` | A merkle event for this transfer (it makes the transfer public and provable to another chain) |
| 2 | `TransferFlags::WAIT` | Wait for the receiver's acknowledgement even where the transfer would have landed |
| 128 | `TransferFlags::BY_ISSUER` | On an event only, never taken from a caller: the movement is the issuer's own account of it (`issuerEvent`) |

Any other bit from a caller is refused ("no such transfer flags").

Source: `rust/psibase/src/services/tokens.rs:520`, `core/src/lib.rs:152`

#### Terms (type)

The terms of a row (`Escrow.terms`; `setOffer`, `setOrder`, `getOffer`, the `terms` of
`transfer`): what an address is, fixed when it opens.

| Bit | Constant | Meaning |
|---|---|---|
| 1 | `Terms::TRUSTEE_WITHDRAWS` | The trustee may take funds out |
| 2 | `Terms::BENEFICIARY_WITHDRAWS` | The beneficiary may |
| 4 | `Terms::ANYONE_DEPOSITS` | Somebody other than the two may deposit. On an account's own balance: "accept" |
| 8 | `Terms::LINKS` | The trustee links this row's transfers by counterparty: each is on the chain of (the trustee, each other account of the transfer), read by `transfersIn`. Never on an own balance |
| 16 | `Terms::REFUSES` | An own balance only: deposits by others are refused ("reject"). Never offered |
| 32 | `Terms::KEEP_ZERO` | The row stays when it is empty |
| 64 | `Terms::ALL_OR_NOTHING` | Funds leave only as the whole amount |

An offer or a set-up takes at least one of 1 and 2, and no bit but 1, 2, 4, 8, 32, 64 ("no
such escrow terms"). 0 as an argument states nothing; 0 in an answer means there is no row.
See [Terms](#213-terms) for the rules.

Source: `rust/psibase/src/services/tokens.rs:551`, `core/src/lib.rs:92`

#### Orders (type)

The orders of a row (`Escrow.orders`; the event `OrdersSet`): the bits that change during
its life, each by one party.

| Bit | Constant | Meaning |
|---|---|---|
| 1 | `Orders::TRUSTEE_PROVES` | The trustee's standing order: every transfer out of the address emits a merkle event |
| 2 | `Orders::BENEFICIARY_PROVES` | The beneficiary's, likewise (both by `setOrder`) |
| 4 | `Orders::FROZEN` | Frozen by the token's issuer (`freeze`): nothing arrives and nothing leaves, for everybody but the issuer |

Source: `rust/psibase/src/services/tokens.rs:579`, `core/src/lib.rs:134`

#### TokenSettings

A token's settings (`TokenRow.flags`; `createWith`, `createNamed`, `setTokenConf`). The
first three are rights the issuer gives up, each for good: they are turned on
(`setTokenConf`) and never off.

| Bit | Constant | Meaning |
|---|---|---|
| 1 | `TokenSettings::UNRECALLABLE` | The issuer gave up taking funds from others' addresses by its right |
| 2 | `TokenSettings::UNFREEZABLE` | It gave up freezing |
| 4 | `TokenSettings::UNCANCELLABLE` | It gave up cancelling the issuance |
| 8 | `TokenSettings::KEEPS_HISTORY` | The issuer keeps a list of every transfer of the token (the query `tokenHistory`). Only on a token with 16. The one setting that goes on and off: by `setHistory`, or given at creation; `setTokenConf` refuses it |
| 16 | `TokenSettings::ISSUER_SEES_ALL` | The issuer may read every balance and transfer of the token. Given when the token is created or never; never taken off |

Any other bit is refused ("no such setting").

Source: `rust/psibase/src/services/tokens.rs:607`, `core/src/lib.rs:215`

#### Proxies

Issuer overrides: the groups of a token's actions that are routed to its issuer's service
(`TokenRow.proxies`: now; `TokenRow.may_proxy`: may still come to be; `setProxies`,
`giveUpProxy`, `createWith`, `createNamed`).

| Bit | Constant | Actions |
|---|---|---|
| 1 | `Proxies::TRANSFER` | `transfer` and `burn` |
| 2 | `Proxies::ACCEPT` | `accept` (the issuer approves its holders). A token without this bit in `may_proxy` is open to all |
| 4 | `Proxies::SET_UP` | `setOrder` and `setOffer` |
| 8 | `Proxies::READ` | `getBalance` and `getEscrow` |

Any other bit is refused ("the token may not proxy this").

Source: `rust/psibase/src/services/tokens.rs:634`, `core/src/lib.rs:249`

The rules' own constants, as plain bytes, are in `core/src/lib.rs` (`kind`, `terms`,
`orders`, `flag`, `token_flag`, `proxy`). The client plugin's API crate keeps plain `u8`
for these bytes (see Open questions).

#### Limits

The limits of the service and of the wallet's plugin, as constants of the source.

| Constant | Value | Meaning |
|---|---|---|
| `MAX_MEMO` | 80 | Longest memo, in bytes |
| `MAX_DATA` | 256 | Most `data` a transfer carries, in bytes |
| `MAX_PRECISION` | 8 | Most decimal places |
| `MAX_ICON_SIZE` | 32,768 | Largest icon the wallet's plugin takes, in bytes (`plugin/src/logic.rs:105`). Not a rule of the service, which keeps a handle and knows no size |
| `MAX_SWEEP` | 32 | Most items one `sweep` removes |
| `MAX_CANCEL_DAYS` | 30 | Longest the issuer keeps the sweep to itself |
| `PROOF_DAYS` | 30 | How long a merkle event's proof is kept |
| `MAX_NAME` | 18 | Longest token name, in characters |
| `LOG_RETENTION_SECONDS` | 47,347,200 | How long the history log keeps an entry: 548 days (18 months), in seconds |
| `PRUNE_PER_ENTRY` | 2 | How many expired entries each new log entry removes |
| `MAX_CLEAN` | 64 | Most entries one `cleanLog` removes |
| `SCAN_BUDGET` | 512 | Most log entries one call of `transfersIn` reads while it leaves out a party's entries that are no transfers (query service) |

Source: `core/src/lib.rs:59`, `core/src/lib.rs:272`, `service/src/lib.rs:258`,
`core/src/name.rs:32`


### 4.7 Types of the client plugin

The entries are grouped by use, in this order: paging; the state of the plugin; tokens; what
the user holds; history; commands; display-ready answers; forms and links; what other apps
ask; what other apps read; profiles; the plugin's own store. Inside a group a
record comes before the constants it uses. `#### Not established` is the last entry.

The interface is the crate `tokens-client-api`
(`packages/user/Tokens/client-plugin/api/src/lib.rs`). A *view* is a program that shows the
wallet to a person (a web page, a terminal). A view links this crate and calls its methods.

Words used in every entry:

- **Address.** Every amount of a token is at one address `{trustee, beneficiary, kind, tag}`.
  The *trustee* is the account that holds the amount. The *beneficiary* is the account it is
  held for. The *kind* is a number from 0 to 255 that says what the address is (the wallet's
  pages call it the *type*). The *tag* tells several addresses of the same two accounts and
  kind apart.
- **Own balance.** The address where trustee and beneficiary are the same account, kind 0,
  no tag. It is what an account can spend.
- **Escrow.** Any other address: an amount one account holds for another, or for itself.
- **Waiting transfer.** A transfer that did not go into the receiver's balance. The amount
  is at a temporary escrow of kind 1: the sender (trustee) holds it for the receiver
  (beneficiary) until the receiver accepts it or sends it back, or the sender takes it back.
- **Accepting a token.** An account agrees to the terms of the token's issuer. This opens
  the account's own balance of the token. Without it nothing goes into that balance.
- **Issuer.** The account that created the token. It never changes.
- **Frozen.** The issuer has blocked an address: nothing goes in and nothing comes out, for
  everybody but the issuer.
- **Standing order.** A setting a trustee or beneficiary puts on an address: while it is
  set, every transfer out of that address emits an event that can be proven to another chain.
- **Decimal text.** An amount as text with exactly the token's number of decimal places and
  no thousands separator: `"1204.5000"` for a token with 4 places. This is the form of every
  amount unless the entry says otherwise.
- **Grouped.** Decimal text with a comma between groups of three digits of the whole part:
  `"1,204.5000"`. Used in the display-ready records.
- **Smallest unit.** The amount as a whole number: decimal text without its point.
  `"12.5000"` of a token with 4 places is 125000 units.
- **Account names** are text (`"alice"`). Inside a sentence the plugin writes an account as
  `@alice` and lists the name in the record's `names` member. A view marks `@<name>` only
  for the names listed, and only in the members the entry names.
- **The plugin's tables** are rows the plugin keeps through its host (the program that runs
  the plugin). They hold the first page (at most 100 rows) of each of the user's lists on
  the chain, kept current by the token service's events.

---

**Paging**

#### `Page` (client plugin type)

Which page of a list a method is asked for.

Used by: every method that returns a `Connection<T>` takes one as `page`.

| Member | Type | Meaning |
|---|---|---|
| `first` | optional u32 | Read this many rows from the front, after `after` |
| `after` | optional text | A cursor: rows after it are read. Absent or empty: from the start |
| `last` | optional u32 | Read this many rows from the back, before `before` |
| `before` | optional text | A cursor: rows before it are read. Absent or empty: from the end |

- Exactly one of `first` and `last` must be given. With neither the call fails ("a page needs
  a size"); with both it fails too.
- A size above 100 is read as 100 (`MAX_PAGE`).
- A cursor is text that an earlier answer gave (`Edge.cursor`, `PageInfo.start_cursor`,
  `PageInfo.end_cursor`). A view does not make one up.
- Some lists are read forward only (`first` and `after`): `history`, `activity`,
  `token_history`, `address_history`, `sub_accounts_of`, and any page of `balances`,
  `waiting`, `held_for_me` or `sub_accounts` that is past the rows the plugin's tables hold.

Source: `rust/psibase_client_plugin/src/page.rs:16`

#### `MAX_PAGE` (client plugin constants)

| Constant | Value | Meaning |
|---|---|---|
| `MAX_PAGE` | `100` | The most rows in one page, whatever size is asked for |

Source: `rust/psibase_client_plugin/src/page.rs:10`

#### `Connection<T>` (client plugin type)

One page of a list of `T`.

Used by: `balances` (`BalanceLine`), `waiting` (`PendingTransfer`), `held_for_me` (`Held`),
`issued_tokens`, `issued_by_user` (`TokenInfo`), `history`, `token_history`,
`address_history` (`Activity`), `activity` (`ActivityRow`), `permissions`,
`payment_permissions` (`StandingPermission`), `requests` (`Request`),
`accounts` (`AccountRow`), `figures` (`TokenFigures`), `waiting_rows`
(`WaitingRow`), `sub_accounts`, `sub_accounts_of` (`SubAccount`), `decisions` (`Asking`),
`readers` (`BalanceReader`), `acceptances` (`AcceptanceOf`), `balances_of_user`
(`UserBalance`).

| Member | Type | Meaning |
|---|---|---|
| `edges` | list of `Edge<T>` | The rows of the page, in the list's order |
| `page_info` | `PageInfo` | Whether there are rows before and after, and the page's cursors |
| `block` | u32 | The block the page was read at. 0: the rows do not come from the chain |

- In JSON the member `page_info` is written `pageInfo`.
- A page can hold fewer rows than asked for and still have a next page. This happens where
  the plugin leaves rows out of a page it read (`sub_accounts`, `activity` with an address,
  `acceptances`, `decisions`, `readers`). `page_info.has_next_page` is what says whether the
  list goes on.

Source: `rust/psibase_client_plugin/src/page.rs:83`

#### `Edge<T>` (client plugin type)

One row of a page with its cursor.

Used by: `Connection<T>.edges`.

| Member | Type | Meaning |
|---|---|---|
| `node` | `T` | The row |
| `cursor` | text | The row's place in the list. Given back as `Page.after` or `Page.before` |

Source: `rust/psibase_client_plugin/src/page.rs:74`

#### `PageInfo` (client plugin type)

What a page says about the rest of its list.

Used by: `Connection<T>.page_info`.

| Member | Type | Meaning |
|---|---|---|
| `has_next_page` | bool | There are rows after this page |
| `has_previous_page` | bool | There are rows before this page |
| `start_cursor` | text | The cursor of the first row of the page. Empty: the page has no row |
| `end_cursor` | text | The cursor of the last row. Give it as `Page.after` for the next page |

- In JSON the members are written `hasNextPage`, `hasPreviousPage`, `startCursor`,
  `endCursor`.
- Where the plugin's tables end and the chain has more rows, `has_next_page` is true and
  `end_cursor` is a cursor that continues at the node.

Source: `rust/psibase_client_plugin/src/page.rs:66`

---

**The state of the plugin**

#### `Summary` (client plugin type)

Who the plugin serves, how current its tables are, and how many rows it holds.

Used by: `summary()` returns it.

| Member | Type | Meaning |
|---|---|---|
| `user` | text | The signed-in account. Empty: nobody is signed in |
| `block` | u32 | The block the tables are current as of. 0: no answer has come yet |
| `status` | text | A `sync` value |
| `reason` | text | Why the tables are not live. Empty where no reason was recorded |
| `balances` | u32 | How many tokens the plugin holds a line for |
| `waiting_for_me` | u32 | How many waiting transfers the user is the receiver of |
| `waiting_from_me` | u32 | How many waiting transfers the user sent |
| `held_for_me` | u32 | How many escrows the user is the beneficiary of (no waiting transfers) |
| `open_requests` | u32 | How many commands were asked and have neither been applied nor failed |
| `more_balances` | bool | The user has more rows on the chain than the tables hold |
| `more_waiting` | bool | The same, for the two `waiting_*` counts |
| `more_held` | bool | The same, for `held_for_me` |

- The counts are of the rows the plugin holds, not of the chain. Where a `more_*` member is
  true, a view writes "100+" and never a total.
- `balances` counts a token as soon as the plugin holds any address of it for the user. A
  token of which something only waits for the user is counted too.
- `held_for_me` counts the user's own sub-accounts (see `SubAccount`): the user is their
  trustee and their beneficiary.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:43`; filled at
`packages/user/Tokens/client-plugin/src/state.rs:1152`

#### `sync` (client plugin constants)

Whether what the plugin holds is current. The values of `Summary.status`.

| Constant | Value | Meaning |
|---|---|---|
| `STARTING` | `"starting"` | The first answer from the node has not come. Reads wait for it |
| `LIVE` | `"live"` | Current as of `Summary.block`, and kept current by events |
| `ANSWERED` | `"answered"` | Read at `block`; the node sends no events now. A snapshot |
| `STALE` | `"stale"` | As of `block` and no longer kept current. It is being read again |
| `FAILED` | `"failed"` | The node refused the wallet's query. `reason` is the node's word |

- `ANSWERED` is set when the node answered the query and has no place for another
  subscriber. The host asks again later.
- With `FAILED`, reads that waited for the first answer fail.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:20`

#### `Liveness` (client plugin type)

Whether the wallet is being kept current, in words a view shows as they are.

Used by: `liveness()` returns it; `Home.liveness`; the event `liveness_changed(liveness)`.

| Member | Type | Meaning |
|---|---|---|
| `state` | text | A `live` value |
| `label` | text | One or two words: "Live", "Connecting", "Reconnecting", "Not live", "Stalled" |
| `title` | text | What the label means, in a sentence |
| `text` | text | The whole line: "Live · head block 120 · heard 10:00:01 UTC" |
| `head` | u32 | The highest block number the subscription has brought. 0: none |
| `block` | u32 | The block the tables are current as of. 0: no answer yet |
| `heard` | text | When the node was last heard from: `HH:MM:SS`, UTC. Empty: never |
| `quiet_ms` | u64 | Milliseconds since the node was last heard from, when this was answered |
| `stall_ms` | u64 | The silence, in milliseconds, after which the state is `silent`: 5000 |

- `heard` and `quiet_ms` come from the clock of the device the plugin runs on.
- `quiet_ms` is 0 where the node was never heard from.
- The label for the state `failed` is "Reconnecting", the same as for `ended`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1911`; filled at
`packages/user/Tokens/client-plugin/src/show.rs:776`

#### `live` (client plugin constants)

The values of `Liveness.state`, and the stall time.

| Constant | Value | Meaning |
|---|---|---|
| `STARTING` | `"starting"` | The first answer has not come |
| `LIVE` | `"live"` | Followed by events, and heard from within `STALL_MS` |
| `SILENT` | `"silent"` | The stream is open and nothing came for longer than `STALL_MS` |
| `ENDED` | `"ended"` | The stream ended; it is being asked for again |
| `SNAPSHOT` | `"snapshot"` | Read once; the node sends no events now |
| `FAILED` | `"failed"` | The node refused the wallet's query |
| `STALL_MS` | `5000` (u64) | How long without news is a stall, in milliseconds |

Each state follows from `sync`: `live` gives `LIVE` or `SILENT`, `answered` gives
`SNAPSHOT`, `stale` gives `ENDED`, `failed` gives `FAILED`, anything else `STARTING`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1940`; the rule is at
`packages/user/Tokens/client-plugin/src/show.rs:763`

#### `Card` (client plugin type)

What the wallet says of itself on the user's landing page (the page that shows the user's
apps as cards). The type belongs to `psibase_client_plugin`, not to the wallet.

Used by: `card()` returns it. Only the wallet's own view and the landing page's plugin
(the app `www`) are answered; any other caller gets a failure.

| Member | Type | Meaning |
|---|---|---|
| `title` | text | The app's name for a person: "Wallet" |
| `lines` | list of text | Short lines of what matters now |
| `notice` | text | Something the user should act on. Empty: nothing |

- `lines` holds the first two lines of the plugin's table of balances, each as decimal text and
  the token's label ("96.5000 psi"); then "and more" if there are more. With no balance: "You hold
  no tokens yet". With nobody signed in: "Sign in to see what you hold".
- `notice` is "<n> waiting for you to accept" where transfers wait for the user ("<n>+"
  where `Summary.more_waiting` is true).

Source: `rust/psibase_client_plugin/src/card.rs:44`; filled at
`packages/user/Tokens/client-plugin/src/plugin.rs:2029`

---

**Tokens**

#### `SERVICE` (client plugin constants)

| Constant | Value | Meaning |
|---|---|---|
| `SERVICE` | `"tokens"` | The account the token service has where it is the network's own |

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:17`

#### `TokenInfo` (client plugin type)

A token's public details: what it is called, how its amounts are written, how much exists, and
which rights its issuer still has.

Used by: `token(id)`, `find_token(name)` return it (or nothing); `issued_tokens`,
`issued_by_user` list it; the event `token_changed(token)` carries it; member of
`BalanceLine`, `Acceptance`, `AccountRow`, `Groups`, `TokenFigures`, and of the tables
`Token` and `Issued`.

| Member | Type | Meaning |
|---|---|---|
| `id` | u32 | The token's number. It never changes. 0 is no token |
| `precision` | u8 | How many decimal places an amount of the token has |
| `name` | text | The name its issuer gave it ("usd-savings"). Empty: none |
| `label` | text | What the token is called, and what a person types for it. A view shows this and decides nothing |
| `unrecallable` | bool | The issuer gave up its right to transfer from any address |
| `issued` | decimal text | How much was ever issued |
| `retired` | decimal text | How much was destroyed |
| `max_issued` | decimal text | The most that may ever be issued |
| `icon` | bytes | The handle of the token's icon in the content store: the 36 bytes of its content id. Empty: no icon |
| `unfreezable` | bool | The issuer gave up freezing addresses. It may still unfreeze |
| `issuer` | text | The account that created the token |
| `approves_holders` | bool | The issuer chooses who may accept the token |
| `open_to_all` | bool | The issuer can never choose who holds the token |
| `issuer_sees_all` | bool | The issuer may read every balance and transfer of the token |
| `keeps_history` | bool | The token keeps a record of every transfer of it for its issuer (`set_history`); only with `issuer_sees_all` |
| `uncancellable` | bool | The issuer gave up cancelling the issuance |
| `proxies` | u8 | Bits (`proxy`): the action groups sent to the issuer's service now |
| `may_proxy` | u8 | Bits (`proxy`): the action groups the issuer may still send there |
| `cancelled` | u32 | 0, or the issuance is cancelled and this is a time in seconds since 1970 |

- `label` is made by the one display rule (`tokens_core::name::label`): the name alone where
  it is the issuer's account name ("psi": the token `psi` of the account `psi`); else
  `issuer.name` ("mybank.usd-savings"); and `issuer.#number` ("alice.#7") while the issuer has
  not named the token. Nothing is upper-cased. The plugin fills it for every token it knows. A
  record with an empty `label` is a token the plugin could not read; the plugin's own sentences
  call such a token "Token #<number>" (`show::unknown_token`).
- There is no method on the type that makes a label or a note beside it: `label` is a member,
  filled by the plugin.
- `icon` is bytes, not text. A page asks its own host for the image, at
  `/proxy/ipfs/ipfs/<the content id's text>` (`psibase::package_handle_text`: `b`, then the
  bytes in base32, lower case, no padding); outside a page the image is read from the Files
  app's host, `https://ipfs.<network>/ipfs/<that text>`. Where the store has no such file, the
  view shows no icon.
- What exists now is `issued` less `retired`.
- `approves_holders` is true when the bit `proxy::ACCEPT` is set in `proxies`.
- `open_to_all` is true when the bit `proxy::ACCEPT` is not set in `may_proxy`. The two are
  never both true.
- `issuer_sees_all` is fixed when the token is created.
- `may_proxy` not 0: the token is run by its issuer's contract, and a view says
  `RUN_BY_ISSUER`.
- `cancelled` not 0: nothing of the token moves again. The value is the time from which
  anyone, not only the issuer, may remove what is stored of it.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:87`; filled at
`packages/user/Tokens/client-plugin/src/state.rs:518`; `packages/user/Tokens/client-plugin/src/show.rs:72`

#### `proxy` (client plugin constants)

The groups of a token's actions that its issuer may send to its own service first. The bits
of `TokenInfo.proxies` and `TokenInfo.may_proxy`, and of the arguments of `create_named`,
`create_proxied`, `set_proxies` and `give_up_proxy`.

| Constant | Value | Meaning |
|---|---|---|
| `TRANSFER` | `1` (u8) | Transfers. In words: "transfers" |
| `ACCEPT` | `2` (u8) | Accepting the token. In words: "who may hold it" |
| `SET_UP` | `4` (u8) | In words: "setting up escrows and offers" |
| `READ` | `8` (u8) | Reading balances. In words: "balances" |

`proxy::words(bits)` gives the words for a set of bits, joined by ", ", and "nothing" for 0.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1155`

#### `RUN_BY_ISSUER` (client plugin constants)

| Constant | Value |
|---|---|
| `RUN_BY_ISSUER` | The text in the block below, on one line |

```
this token is run by its issuer's contract; the network guarantees only its interface
```

What the wallet says of every token whose `may_proxy` is not 0. `Groups.notes` holds it as
"Note: <the text>." for such a token that is not cancelled.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1189`

#### `flag` (client plugin constants)

The names of a token's settings that its issuer changes with `set_flag(token, flag,
enabled)`.

| Constant | Value | Meaning |
|---|---|---|
| `UNRECALLABLE` | `"unrecallable"` | Once set, the issuer can no longer take from holders |
| `UNFREEZABLE` | `"unfreezable"` | Once set, the issuer can no longer freeze an address |
| `APPROVES_HOLDERS` | `"approves-holders"` | The issuer chooses who may accept the token |
| `OPEN_TO_ALL` | `"open-to-all"` | Once set, anyone may accept; the issuer never chooses holders |
| `UNCANCELLABLE` | `"uncancellable"` | Once set, the issuer can no longer cancel the issuance |

- `APPROVES_HOLDERS` can be turned on and off. `set_flag` does it by setting or clearing
  `proxy::ACCEPT` in the token's `proxies`.
- `OPEN_TO_ALL` cannot be turned off: `set_flag` with `enabled` false fails ("open-to-all
  cannot be turned off again"). Turning it on gives up `proxy::ACCEPT` for good.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1138`; `set_flag` is at
`packages/user/Tokens/client-plugin/src/plugin.rs:4233`

#### `TokenStats` (client plugin type)

A token's public totals, read from the node when asked.

Used by: `token_stats(id)` returns it, or nothing where there is no such token.

| Member | Type | Meaning |
|---|---|---|
| `transfers` | text, digits | How many movements made the tokens another account's |
| `volume` | decimal text | How much those movements moved in all |
| `custody_moves` | text, digits | How many movements changed who keeps an account's tokens |
| `custody_volume` | decimal text | How much those movements moved in all |
| `holders` | u32 | How many accounts have an own balance of the token that is not zero |
| `issued` | decimal text | Everything ever minted of the token up to the moment the totals are of, with the token's decimal places |
| `retired` | decimal text | Everything ever burned of the token up to that moment |
| `day` | u32 | The day these are the totals of: days since 1 January 1970 |

- A movement counts in `custody_moves` when, after it, the same account's tokens were in
  another account's keeping (into an app's, or out of it).
- The counts are text because they are written from digits of any length. The amounts have
  the token's places.
- The plugin passes these on from the token service's query `tokenStats`. How the service
  counts them is not established here (see the last entry).

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:150`; read at
`packages/user/Tokens/plugin/src/logic.rs:550`

#### `Acceptance` (client plugin type)

Where the signed-in user stands with one token.

Used by: `acceptance_state(token)` returns it. For the wallet's own view only.

| Member | Type | Meaning |
|---|---|---|
| `token` | `TokenInfo` | The token the answer is about, with its public details (number, precision, name, issuer) |
| `accepted` | bool | The user has accepted the token: its own balance exists (it may be empty) |
| `standing` | text | A `standing` value: what the issuer recorded for the user |
| `refused` | bool | Accepting now would fail because the issuer rejected the user |

`refused` is true only when all three hold: the user has not accepted, `standing` is
`"rejected"`, and `proxy::ACCEPT` is set in the token's `may_proxy`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:677`; the rule is at
`packages/user/Tokens/plugin/src/logic.rs:699`

#### `standing` (client plugin constants)

What a token's issuer recorded for an account before that account accepted the token. The
values of `Acceptance.standing`, of the answer of `holder(token, account)`, and of the
answer of `holder`. `allow_holder` records `approved`, `deny_holder` records `rejected`,
and `forget_holder` leaves `none`.

| Constant | Value | Meaning |
|---|---|---|
| `NONE` | `"none"` | Nothing is recorded |
| `APPROVED` | `"approved"` | The issuer approved the account |
| `REJECTED` | `"rejected"` | The issuer rejected the account |

A record binds only an account that has not accepted the token yet.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:633`

#### `state` (client plugin constants)

What the user does with what other accounts send to their own balance of a token. The
values of `BalanceLine.state`, of the argument of `set_token_state`, and of `Draft.option`
for a `token-state` draft.

| Constant | Value | Meaning |
|---|---|---|
| `ASK` | `"ask"` | A payment waits, held by its sender, until the user accepts or declines it |
| `ACCEPT` | `"accept"` | A payment goes straight into the balance |
| `REJECT` | `"reject"` | A payment is refused: nobody can send the user this token |

`ASK` is what an account has that never set anything, and what a line shows for a token the
user has not accepted.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:202`

#### `AcceptanceOf` (client plugin type)

One token the user has accepted, as another app is told it.

Used by: `acceptances(page)` lists it. Answered only to an app the user gave the read grant
(see `read`).

| Member | Type | Meaning |
|---|---|---|
| `token_id` | u32 | The token's number |
| `state` | text | `"accepted"` or `"rejected"` (`accepted::ACCEPTED`, `accepted::REJECTED`) |

- Only tokens the user has accepted are listed. `"rejected"` means the user accepted the
  token and then set its `state` to `reject`.
- The list is made from the plugin's tables, so it reaches as far as the user's first 100
  lines.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:657`

#### `accepted` (client plugin constants)

What another app is told of the user and one token. The answer of `acceptance(token)` and
the values of `AcceptanceOf.state`.

| Constant | Value | Meaning |
|---|---|---|
| `NONE` | `"none"` | The user has not accepted the token |
| `ACCEPTED` | `"accepted"` | The user has accepted it |
| `REJECTED` | `"rejected"` | The user accepted it and now refuses it: nobody can send it to them |

What the issuer recorded for the user (`standing`) is not part of this answer.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:645`

---

**What the user holds**

#### `Address` (client plugin type)

An address of a token, as text.

Used by: argument of `address_history`, `address_at`, `activity`, `take`, `freeze`, `sweep`,
`transfer`, `set_order`, `revoke_payment`, `request_payment`; member of `Requested`,
`StandingPermission`, `Source`, `Draft`, `AccountRow`, `GroupRow`.

| Member | Type | Meaning |
|---|---|---|
| `trustee` | text | The account that holds the amount |
| `beneficiary` | text | The account it is held for |
| `kind` | u8 | The kind of the address |
| `tag` | u64 | The tag; 0 for none. A tag needs a kind: an address of kind 0 has none |
| `name` | text | The tag as a name, where the address is one of the user's own sub-accounts and the tag a name's code (`Address::tag_name`). Empty everywhere else |

- Kinds: 0 no kind (with trustee and beneficiary the same and no tag: an own balance);
  1 a waiting transfer; 2 the issuer's unissued amount; 3 the issuer's retired amount; 4 to
  15 are reserved and refused; 16 and up are the trustee's own to give a meaning.
- `name` is written by the plugin (`Address::named_for(user)`). Where an app gives an address, `name` is
  ignored.
- All members empty and `kind` 0 means "the user's own balance" in `request_payment.from`
  and in `Source.from`.
- Helpers: `Address::own(account)` makes an own balance; `Address::held(trustee,
  beneficiary, kind)` an escrow without a tag; `is_own()` says whether it is an own balance.
- Text form, `words()`: "alice" for an own balance; "alice's own holding of type 16
  "savings"" where trustee and beneficiary are the same; "what exchange holds for alice
  (type 16 tag 3)" otherwise. A tag is added in double quotes where `name` has it; any other
  tag as " tag <number>" in decimal digits; no tag adds nothing.
- `is_pocket_of(user)`: both accounts are `user`. `tag_name(user)` and `tag_text(user)` are the
  display rule for this address as `user` is shown it.
- This record is NOT the 25-byte `Address` of the service: its accounts are names as text and
  it has the member `name`. The plugin turns it into the service's `Address` when it packs an
  action. See Open questions.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:465`

#### `MAX_NAME`, `tag_of_name`, `tag_name` (client plugin constants)

How a name is a tag, and how a tag is shown and read.

| Constant | Value | Meaning |
|---|---|---|
| `MAX_NAME` | `18` (usize) | The most characters of a name that is a tag |
| `NOT_A_NAME` | text | The refusal for a text of another shape: "a name here is 1 to 18 lower-case letters, digits and hyphens, starting with a letter, with no two hyphens together (no capitals, spaces or other characters)" |
| `NAME_TOO_LONG` | text | The refusal for a name of the right shape whose code needs more than 64 bits: "that name is too long to store: a name is kept in 64 bits, and this one needs more; try a shorter one" |

A name can be a tag when it is 1 to 18 characters `a`-`z`, `0`-`9` and `-`, a letter first,
with no two hyphens together, and its code fits 64 bits (the coder of a token's name,
`psio::compress_name::name_to_number`). Most names of 12 characters or fewer fit; a longer
one fits where its letters are common ones. Names are compared exactly, and a capital is not
a name's: the wallet lower-cases what a person types before it asks.

| Function | What it gives |
|---|---|
| `name_refusal(name)` | Why a text is not such a name, in words; nothing where it is one |
| `tag_of_name(name)` | The tag: the name's 64-bit code; or the refusal |
| `tag_name(tag, kind, own_pocket)` | Whether a tag is shown as a name, and which: the one rule for every row, form, link and sentence. A name only at one of the user's own sub-accounts: `own_pocket` (trustee and beneficiary both the user), `kind` 16 or 17, and the tag a name's code. Nothing everywhere else |
| `tag_text(tag, kind, own_pocket)` | A tag as it is shown to a person: nothing for 0; the name where `tag_name` gives one ("savings"); else the number in decimal digits ("3"). Never hex |
| `tag_of_text(text)` | The same read back: nothing is 0; digits are the number (no sign, no leading zero, at most what 64 bits hold; else "<text> is not a tag's number: a tag is a whole number up to 18446744073709551615, written without leading zeros"); anything else is a name ("a tag is a number or a name: <why>") |
| `typed_name(typed)` | A sub-account's name as a person typed it: trimmed and lower-cased, then the name and its tag, or the refusal |
| `typed_tag(typed, kind, own_pocket)` | A tag as typed in a form or put there by a row, at an address of that type that is the user's own or not: trimmed and lower-cased; nothing is 0 and digits are the number, anywhere; a word only at the user's own sub-account (the condition of `tag_name`), where it is the sub-account's name. Anywhere else a word is refused, never turned into its number: `TAG_IS_NOT_A_WORD`, "A tag here is a number. A word is only the name of one of your own sub-accounts." |

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:368`, `:385`, `:401`, `:430`,
`:440`, `:454`, `:474`, `:483`

#### `BalanceLine` (client plugin type)

One token as the user holds it.

Used by: `balances(page)` lists it; the event `balance_changed(balance)` carries it.

| Member | Type | Meaning |
|---|---|---|
| `token` | `TokenInfo` | The token this line is the user's holdings of, with its public details |
| `amount` | decimal text | What the user can spend: the amount of their own balance |
| `held_for_me` | decimal text | The total the user is the beneficiary of and may withdraw |
| `held_for_others` | decimal text | The total the user is the trustee of |
| `state` | text | A `state` value |
| `frozen` | bool | The issuer has frozen the user's own balance |
| `accepted` | bool | The user has accepted the token |

- The two totals are sums over the addresses the plugin holds. The own balance is in
  neither.
- `held_for_me` adds every address whose beneficiary is the user and whose terms let the
  beneficiary withdraw. This includes waiting transfers sent to the user and the user's own
  sub-accounts. It leaves out what only the trustee can move (fuel, for example).
- `held_for_others` adds every address whose trustee is the user. This includes waiting
  transfers the user sent and the user's own sub-accounts.
- A sub-account of the user's own is therefore in both totals.
- `accepted` false: the line is there only because something waits or is held for the
  user. For a token past the first 100 lines the plugin reads as not accepted; ask
  `acceptance_state`.
- In the event: all three amounts zero means the line is gone.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:218`; the sums are at
`packages/user/Tokens/core/src/view.rs:288`

#### `PendingTransfer` (client plugin type)

A waiting transfer the user sent or is to receive.

Used by: `waiting(page)` lists it; member of `WaitingRow`.

| Member | Type | Meaning |
|---|---|---|
| `token_id` | u32 | The token's number |
| `token` | text | The token's label |
| `creditor` | text | The account that sent it (the trustee of the temporary escrow) |
| `debitor` | text | The account that is to accept it (the beneficiary) |
| `amount` | decimal text | How much waits |
| `memo` | text | What the sender said it is for. Empty where it could not be read |
| `tag` | u64 | The temporary escrow's tag: a number, never 0 |
| `incoming` | bool | True: it waits for the user. False: the user sent it |
| `frozen` | bool | The issuer has frozen it: it cannot be accepted, sent back or taken back |
| `settling` | optional bool | `true` while it is in an `accept_all` transaction this plugin sent |

- `token`: `TokenInfo.label` for a token the plugin knows; "Token #<id>" for one it does
  not.
- `memo` is in no address row. The plugin reads it from the transfer's log entry, whose
  number is the waiting row's tag.
- `tag` is what `accept`, `decline` and `cancel` take to name the transfer.
- `settling` is absent when not set. While it is `true` a view draws the row as being
  accepted and offers nothing on it. It ends when events take the row away, or when the
  transaction was not applied.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:249`; filled at
`packages/user/Tokens/client-plugin/src/plugin.rs:176`

#### `ACCEPT_ALL_MOST` (client plugin constants)

| Constant | Value | Meaning |
|---|---|---|
| `ACCEPT_ALL_MOST` | `16` (u32) | The most transfers `accept_all` accepts in one transaction |

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:287`

#### `Held` (client plugin type)

An escrow the user is the beneficiary of, other than a waiting transfer.

Used by: `held_for_me(page)` lists it.

| Member | Type | Meaning |
|---|---|---|
| `token_id` | u32 | The token's number |
| `token` | text | The token's label (as `PendingTransfer.token`) |
| `custodian` | text | The trustee: the account that holds it |
| `amount` | decimal text | How much is held |
| `kind` | u8 | The address's kind |
| `tag` | u64 | The escrow's tag; 0 for none |
| `withdrawable` | bool | The terms let the beneficiary (the user) take it out |
| `whole_only` | bool | It leaves only as the whole amount |
| `frozen` | bool | The issuer has frozen it |

The list includes the user's own sub-accounts: there `custodian` is the user.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:293`; filled at
`packages/user/Tokens/plugin/src/logic.rs:2332`

#### `EscrowTerms` (client plugin type)

The terms of an escrow: who may take funds out, who may put funds in, and how it behaves.
Terms are fixed when an escrow opens.

Used by: argument `terms` of `set_up_escrow`.

| Member | Type | Bit on the chain | Meaning |
|---|---|---|---|
| `trustee_withdraws` | bool | 1 | The trustee may take funds out |
| `beneficiary_withdraws` | bool | 2 | The beneficiary may take funds out |
| `strangers_deposit` | bool | 4 | An account other than the two may deposit |
| `kept_at_zero` | bool | 32 | The row stays when it is empty |
| `all_or_nothing` | bool | 64 | Funds leave it only as the whole amount |

At least one of the two withdraw members must be true, or setting the escrow up is refused.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:321`; the bits are at
`packages/user/Tokens/plugin/src/logic.rs:1113`

#### `SubAccount` (client plugin type)

An amount of a token the user sets apart under a name. On the chain it is an escrow whose
trustee and beneficiary are both the user, of kind 16 or 17, with a tag. The name is the
tag (`tag_of_name`): the tag is the name's 64-bit code, so the name is read back from the
ledger on any device.

Used by: `sub_accounts(page)` and `sub_accounts_of(token, page)` list it.

| Member | Type | Meaning |
|---|---|---|
| `token_id` | u32 | The token's number |
| `token` | text | The token's label |
| `name` | text | What it is called (`tag_text` of a sub-account): the name its tag is the code of; else the tag's number in decimal digits |
| `named` | bool | True: `name` is a real name. False: `name` is only the tag's digits (a tag made by something other than the wallet); such a row is put into and taken out of by its row like any other |
| `tag` | u64 | The tag: the name's code. Never 0 |
| `amount` | decimal text | How much is in it |
| `keep_when_empty` | bool | True (kind 16): it stays at 0 when emptied. False: see below |

`keep_when_empty` false (kind 17): the sub-account is removed with its last unit.

`name` comes from the tag alone; nothing is kept on the device to name a sub-account.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:326`; filled at
`packages/user/Tokens/client-plugin/src/plugin.rs:3016`

#### `sub_account` (client plugin constants)

The two kinds of escrow the wallet uses for the user's own sub-accounts, and the terms it
offers for each. Under both, the user may take a part out; nobody else can deposit.

| Constant | Value | Meaning |
|---|---|---|
| `KEPT` | `16` (u8) | The kind of a sub-account that is kept when empty |
| `PASSING` | `17` (u8) | The kind of a sub-account that is removed with its last unit |
| `KEPT_TERMS` | `0x23` = 35 (u8) | Terms of `KEPT`: both withdraw, kept at zero |
| `PASSING_TERMS` | `0x03` = 3 (u8) | Terms of `PASSING`: both withdraw |

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:370`

#### `AddressState` (client plugin type)

What is at one address of a token now.

Used by: `address_at(token, address)` returns it. For the wallet's own view.

| Member | Type | Meaning |
|---|---|---|
| `amount` | decimal text | What is there. Zero where there is no row |
| `exists` | bool | There is a row at the address (it may hold nothing) |
| `frozen` | bool | The issuer has frozen it. False where there is no row |

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1069`; read at
`packages/user/Tokens/plugin/src/logic.rs:442`

#### `CustodyTerms` (client plugin type)

What the wallet says before the user deposits with another account (a *custodian*) or takes
back from it. It is about the escrow without a tag that the custodian holds, or would hold,
for the user under one kind.

Used by: `custody(token, custodian, kind)` returns it. For the wallet's own view.

| Member | Type | Meaning |
|---|---|---|
| `takes_deposits` | bool | A deposit by the user would be taken there |
| `withdrawable` | bool | The user may take back what is held there |
| `whole_only` | bool | What is held there leaves only all at once |
| `opened` | bool | There is an escrow there already (it may hold nothing) |
| `held` | decimal text | What is held for the user there now |
| `block` | u32 | The block this was read at. 0: the host gave no block |
| `frozen` | bool | The issuer has frozen the escrow |

- The terms are the escrow's own where it exists, and otherwise those the custodian offers
  now for the kind.
- `takes_deposits` is true when there are such terms and the escrow is not frozen.
- With neither an escrow nor an offer, `takes_deposits`, `withdrawable` and `whole_only`
  are all false.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1106`; read at
`packages/user/Tokens/plugin/src/logic.rs:381`

#### `HolderRow` (client plugin type)

One account that accepted a token, as the token's issuer reads it.

Used by: `HolderPage.holders`.

| Member | Type | Meaning |
|---|---|---|
| `account` | text | The name of an account that accepted the token (one of the token's holders) |
| `amount` | decimal text | The account's own balance of the token |
| `frozen` | bool | The issuer has frozen that balance |

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1080`; read at
`packages/user/Tokens/plugin/src/logic.rs:822`

#### `HolderPage` (client plugin type)

A page of the accounts that accepted a token. This list does not use `Page` and
`Connection`.

Used by: `holders(token, first, after)` returns it. For the token's issuer, where the token
lets its issuer see all.

| Member | Type | Meaning |
|---|---|---|
| `holders` | list of `HolderRow` | The rows of the page |
| `next` | text | Give it as `after` for the next page. Empty: this is the last page |

`next` is the account name of the last row of the page.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1092`

---

**History**

#### `Activity` (client plugin type)

One movement of a token: an amount went from one address to another.

Used by: `history`, `token_history`, `address_history` list it; member of `ActivityRow`.

| Member | Type | Meaning |
|---|---|---|
| `kind` | text | What the movement was (the list below) |
| `token_id` | u32 | The token's number |
| `token` | text | The token's label (as `PendingTransfer.token`) |
| `from_holder` | text | The trustee of the address the amount left |
| `from_owner` | text | The beneficiary of that address |
| `to_holder` | text | The trustee of the address the amount went to |
| `to_owner` | text | The beneficiary of that address |
| `effect` | text | What it did to the user's own balance: "incoming", "outgoing" or "neither" |
| `amount` | decimal text | How much moved |
| `memo` | text | What the account that made this movement said |
| `time` | text | The time of the transfer's block (RFC 3339, UTC, whole seconds: the high half of `seq`) |
| `from_kind` | u8 | The kind of the address the amount left |
| `to_kind` | u8 | The kind of the address it went to |
| `waiting_tag` | u64 | The tag of the waiting transfer it sent or ended. 0 otherwise |
| `sent_memo` | text | For a movement that ended a waiting transfer: what its sender said |
| `by` | text | The account whose act it was |
| `seq` | u64 | The transfer's number (the service's `Seq`): its id and its place in history; a later movement has a larger one. Also its edge's cursor (there as decimal digits) and, where the movement sent a transfer that waits, that transfer's tag |

- `kind` values, from the two addresses and `by`: "minted" (out of the issuer's unissued
  amount); "taken" (by an account that is no party of the address it left: the issuer using
  its right); "burned" (into the retired amount); "fueled", "fuel-used", "fuel-returned"
  (into or out of the fuel the service the network names as billing holds for an account); "credited"
  (into a waiting transfer); "debited" (out of one, to its receiver); "returned" (out of
  one, back to its sender); "transferred" (own balance to own balance); "held" (own balance
  to escrow); "released" (escrow to own balance); "moved" (escrow to escrow); "reported"
  (the issuer's contract's own account of a movement in books it keeps).
- `effect`: "incoming" if the amount arrived in the user's own balance, "outgoing" if it
  left it, "neither" otherwise.
- A transfer that waited is two movements, each with its own `memo`. They share the token,
  sender, receiver and `waiting_tag`, which is the `seq` of the one that sent it.
- `sent_memo` is empty where the movement ended no waiting transfer, and where the sending
  entry has expired (the log keeps an entry 18 months).
- `by` is a party of the address the amount left, or the token's issuer.
- An amount of a token whose places the plugin could not read is written with no decimal
  places.
- Each row's cursor comes from the token service. Pages go from the newest back.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:692`; the kinds are at
`packages/user/Tokens/plugin/src/logic.rs:2381`, the rows at
`packages/user/Tokens/plugin/src/logic.rs:2559`

#### `ActivityRow` (client plugin type)

One movement as a view shows it: the sentence, the figures and the time, ready to draw.

Used by: `activity(token, address, page)` lists it. For the wallet's own view.

| Member | Type | Meaning |
|---|---|---|
| `title` | text | The sentence: "Sent to @bob", "@bob sent this, for you to accept" |
| `names` | list of text | The accounts written `@name` in `title` |
| `memo` | text | `Activity.memo`, as written |
| `sent_memo` | text | `Activity.sent_memo`, as written |
| `amount` | text | Grouped figure and the token's name, no sign: "5.0000 psi" |
| `figure` | text | Grouped figure with its sign, no token: "+5.0000", "−5.0000", "5.0000" |
| `sign` | text | "+", "−" (the minus sign U+2212), or empty |
| `effect` | text | The same as a word: "in", "out" or "none" |
| `kind` | text | `Activity.kind` |
| `token_id` | u32 | The token's number |
| `token_name` | text | The token's label, or "Token #<id>" where nothing is known |
| `time` | text | `Activity.time` |
| `day` | text | The date part of `time`: "2026-12-03". Empty where `time` has no "T" |
| `clock` | text | The first 8 characters after the "T" of `time`: "10:00:01" |
| `activity` | `Activity` | The movement itself |

- `effect` here is not the same text as `Activity.effect`: "incoming" becomes "in",
  "outgoing" becomes "out", "neither" becomes "none".
- A memo is never searched for names.
- `day` and `clock` are UTC, as the node wrote the time. A view with a time zone makes its
  own from `time`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1867`; filled at
`packages/user/Tokens/client-plugin/src/show.rs:675`

---

**Commands**

#### `Request` (client plugin type)

A command the user gave and what became of it. There is no rollback: a command that failed
is a request that says so.

Used by: `requests(page)` lists it, newest first; the event `request_changed(request)`
carries it at each step.

| Member | Type | Meaning |
|---|---|---|
| `id` | u64 | The request's number: 1, 2, 3, ... in each run of the plugin |
| `what` | text | The command in words: "send 5.0000 psi to bob" |
| `status` | text | A `status` value |
| `error` | text | Why it failed. Empty unless `status` is `failed` |
| `transaction` | text | The transaction's id. Empty until it was applied |
| `at` | u64 | When it was asked for: milliseconds since 1 January 1970 |
| `kind` | text | The kind of failure. Empty unless `status` is `failed` |

- `kind` is a failure kind of `psibase_client_plugin::kind`: for example "declined" (the
  user said no), "chain" (the chain refused the transaction; `error` is the service's
  sentence), "unknown-outcome" (no reply came; it may still have happened).
- The rows are in a transient table: they do not outlast the plugin's run.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:760`; written at
`packages/user/Tokens/client-plugin/src/state.rs:1259`

#### `status` (client plugin constants)

Where a command is. The values of `Request.status`.

| Constant | Value | Meaning |
|---|---|---|
| `ASKED` | `"asked"` | Recorded. The user has not approved it yet, or it is being signed |
| `CONFIRMED` | `"confirmed"` | Its transaction was applied |
| `FAILED` | `"failed"` | It was not applied, or its outcome is not known |

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:743`

#### `Receipt` (client plugin type)

The answer to a command that was done.

Used by: `place(draft)` and every command return it: `send`, `accept`, `decline`, `cancel`,
`accept_all`, `withdraw`, `deposit`, `deposit_for`, `burn`, `set_token_state`,
`accept_token`, `create`, `create_with`, `create_named`, `set_issuer_name`,
`create_proxied`, `allow_holder`, `deny_holder`, `forget_holder`, `mint`, `take`, `freeze`,
`set_proxies`, `give_up_proxy`, `cancel_token`, `sweep`, `set_flag`, `set_icon`,
`remove_icon`, `create_sub_account`, `sub_deposit`, `sub_withdraw`, `sub_move`,
`set_offer`, `transfer`, `set_order`, `set_up_escrow`, `pay`.

| Member | Type | Meaning |
|---|---|---|
| `request` | u64 | `Request.id` of the command. 0: nothing was sent to the chain |
| `transaction` | text | The transaction's id. Empty: nothing was sent to the chain |
| `block` | optional u32 | The block the transaction is in. Absent: the host named none |
| `text` | optional text | What a view says: "Sent 5.0000 psi to @bob: applied in block 12" |
| `names` | optional list of text | The accounts written `@name` in `text` |

- A receipt of a transaction is always of an applied one. A command whose outcome is not
  known fails with the kind "unknown-outcome"; it does not return a receipt.
- `text` ends ": applied in block <n>", or ": applied" where the host named no block.
- `place` also returns a receipt for the drafts that send nothing to the chain (`watch`,
  `allow`, `revoke`, `revoke-payment`). Such a receipt has only
  `text` and `names`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:788`; made at
`packages/user/Tokens/client-plugin/src/plugin.rs:352`

#### `NOT_KNOWN` (client plugin constants)

| Constant | Value |
|---|---|
| `NOT_KNOWN` | `"it is not known whether it was applied"` |

Part of the sentence of a command that failed with the kind "unknown-outcome": "Sent 5.0000
psi to @bob; it is not known whether it was applied. Look at the token's activity before
sending it again." A view shows such a failure as it is.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:815`

---

**Display-ready answers**

The records in this group carry finished words. A view draws them and computes none.

#### `Home` (client plugin type)

The head of the wallet's first screen.

Used by: `home()` returns it. For the wallet's own view.

| Member | Type | Meaning |
|---|---|---|
| `user` | text | The signed-in account. Empty: nobody |
| `title` | text | "3 tokens", "1 token", "100 tokens and more" |
| `waiting` | text | "Nothing is waiting for you", "2 transfers waiting for you" |
| `banner` | text | One waiting transfer: "@bob sent you 5.0000 psi". Empty: none waits |
| `banner_memo` | text | That transfer's memo, as written |
| `banner_hint` | text | What to do: "Open it to accept or decline". Empty with no banner |
| `banner_token` | u32 | The token the banner is about. 0: no banner |
| `empty` | text | Why nothing is listed. Empty where something is |
| `liveness` | `Liveness` | Whether what the screen shows is kept current by the node's events, and how long ago the node was last heard from |
| `names` | list of text | The accounts written `@name` in `banner` |

- `empty` is "Sign in to see what you hold." with nobody signed in, and "You hold no tokens
  yet." where no token is listed.
- The screen for `banner_token` is at the route `/token/<id>`.
- Which waiting transfer the banner shows: the API calls it the newest. The code takes the
  last one of the plugin's list. Whether that is the newest in time is not established (see
  the last entry).
- Before the first answer from the node, only `user` and `liveness` are set.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1830`; filled at
`packages/user/Tokens/client-plugin/src/show.rs:876`

#### `Shown` (client plugin type)

The words of one row.

Used by: `AccountRow.shown`, `WaitingRow.shown`.

| Member | Type | Meaning |
|---|---|---|
| `what` | text | The row's first line: "psi", "savings", "@bob sent you" |
| `detail` | text | A second line. May be empty |
| `amount` | text | The grouped figure with the token's name: "1,204.5000 psi" |
| `figure` | text | The grouped figure alone: "1,204.5000" |
| `status` | text | A note on how the row stands. May be empty |
| `actions` | list of `RowAction` | What can be done to the row |
| `names` | list of text | The accounts written `@name` in `what`, `detail` and `status` |

On a screen of one token a view shows `figure`. In a list of several tokens it shows
`amount`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1563`

#### `RowAction` (client plugin type)

One thing that can be done to a row: what its button says and the draft that does it.

Used by: `Shown.actions`, `GroupRow.actions`, `GroupRow.more`, `Form.offers`.

| Member | Type | Meaning |
|---|---|---|
| `label` | text | The button's words: "Send", "Withdraw", "Take back" |
| `primary` | bool | The action a view puts forward |
| `form` | bool | False: `draft` is complete. True: something is asked first |
| `draft` | `Draft` | The draft that does it |

With `form` false a view gives `draft` to `place`. With `form` true it gives `draft` to
`form`, shows what that asks, and then gives the completed draft to `place`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1549`

#### `AccountRow` (client plugin type)

One of the user's accounts of a token: their own balance, a sub-account, or what another
account (a *keeper*) holds for them.

Used by: `accounts(token, page)` lists it. For the wallet's own view.

| Member | Type | Meaning |
|---|---|---|
| `token` | `TokenInfo` | The token the row's amount is of, with its public details |
| `token_name` | text | The token as it is called: its label, or "Token #<id>" |
| `address` | `Address` | The account's address |
| `keeper` | text | The trustee, where it is not the user. Empty: the user keeps it |
| `group` | text | The heading of its group: "Yours", or "Kept by @exchange" |
| `route` | text | The account's fixed address inside the wallet |
| `amount` | decimal text | The amount (not grouped) |
| `spendable` | bool | It is the user's own balance and is not zero |
| `shown` | `Shown` | The row's words and actions |

- Order: the user's own first, token by token (the balance, then that token's
  sub-accounts); then keeper by keeper. A view writes `group` as a heading where it changes.
- `route` is `/token/<id>/<trustee>/<kind>`, with `/<tag>` added where the address has a
  tag. The tag is written by `tag_text`: as its name at the user's own sub-account, else as its
  number in decimal digits.
- What a keeper holds is listed only where its amount is not zero. The user's own balance
  and sub-accounts are listed also at zero.
- Rows come from the plugin's tables (the first page of each of the user's lists).

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1588`; filled at
`packages/user/Tokens/client-plugin/src/show.rs:997`

#### `WaitingRow` (client plugin type)

A waiting transfer with its words and what can be done to it.

Used by: `waiting_rows(page, from_now_on)` lists it. For the wallet's own view.

| Member | Type | Meaning |
|---|---|---|
| `transfer` | `PendingTransfer` | The waiting transfer this row shows: who sent it, to whom, how much, its tag and memo |
| `shown` | `Shown` | Its words and actions |

- Incoming: `shown.what` is "@bob sent you"; the actions are "Accept" (or "Agree and
  accept" where the user holds none of the token and has set nothing for it) and "Decline".
  With `from_now_on` true there is also "Always accept <token>".
- Outgoing: `shown.what` is "You sent @bob"; the one action is "Take back".
- Frozen: no action; `shown.status` says that it is frozen.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1858`; filled at
`packages/user/Tokens/client-plugin/src/show.rs:1185`

#### `FuelSaid` (client plugin type)

What the network's billing service said of the user's fuel. *Fuel* is what the service the
network names as billing holds for an account to pay for that account's transactions. A view that
was told this by the billing service's own plugin passes it on; the wallet's plugin asks
nobody.

Used by: optional argument `fuel` of `groups` and `figures`.

| Member | Type | Meaning |
|---|---|---|
| `token` | u32 | The token fuel is bought with |
| `credit` | decimal text | The credit the billing service keeps for the account in its own table |
| `waiting` | decimal text | What waits in the fuel escrow to be taken into the credit |

It is used only for the token it names. Where the plugin read the fuel escrow's own row, it
uses that row's amount in place of `waiting`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1649`

#### `Groups` (client plugin type)

One token's balances in three groups: the user's own, what others hold for the user, and
what the user holds for others. Each row is one address the user is a party of.

Used by: `groups(token, fuel, rows)` returns it. For the wallet's own view. It is read from
the node when asked and is not kept current by events.

| Member | Type | Meaning |
|---|---|---|
| `token` | `TokenInfo` | The token whose addresses of the user the groups list |
| `token_name` | text | The token as it is called: "psi" |
| `title` | text | The screen's title |
| `accepted` | bool | The user has accepted the token |
| `refused` | bool | The user has not accepted, and the issuer rejected the account |
| `balance` | `GroupRow` | The user's own balance. Always there |
| `yours` | `Group` | The group of the user's own |
| `held_for_you` | `Group` | What others hold for the user |
| `held_by_you` | `Group` | What the user holds for others |
| `to_claim` | text | What waits of a token not accepted, and what claims it. Empty otherwise |
| `notes` | list of text | Sentences about the token as a whole. May be empty |
| `more` | text | Set where a list was not read to its end. Empty: all of it is here |
| `block` | u32 | The block it was read at. 0: the node did not say |
| `names` | list of text | The accounts written `@name` in `to_claim` and `notes` |

- `title` is `token_name`, which is the token's label (`TokenInfo.label`): "psi",
  "alice.gold", "alice.#3".
- `balance.figure` is the token screen's "to spend". For a token whose balances its issuer
  keeps (`proxy::READ` in `proxies`) it is what the issuer's contract answered, or "not
  answered"; `balance.note` then says so.
- `yours.total` is the balance and the sub-accounts together. `yours.rows` holds the
  balance and each sub-account, and is empty where there is no sub-account.
- `to_claim` example: "100.0000 waiting from @genesis: accept psi's terms to claim it". With
  `refused` true it says that the issuer rejected the account and that it can only be sent
  back. The sender is named only where one account sent all of it.
- `notes`: for a cancelled token, a sentence that says so and names the issuer; else, for a
  token with `may_proxy` not 0, "Note: " and `RUN_BY_ISSUER`.
- `more` is "There are more than were read: the totals are of these rows." A view then asks
  again with a larger `rows` (0 reads 100 of each list; the most is 1000).

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1746`; filled at
`packages/user/Tokens/client-plugin/src/show.rs:2052`

#### `Group` (client plugin type)

One of the three groups of a token's balances.

Used by: `Groups.yours`, `Groups.held_for_you`, `Groups.held_by_you`.

| Member | Type | Meaning |
|---|---|---|
| `id` | text | A `group` value |
| `heading` | text | "YOURS", "HELD FOR YOU", "HELD BY YOU FOR OTHERS" |
| `role` | text | A few words under the heading. Empty for the user's own |
| `party_heading` | text | The heading of the first column. Empty for the user's own |
| `name_heading` | text | "Name" |
| `amount_heading` | text | "Amount" |
| `total` | text | What the group's rows add up to, grouped: "222.4500" |
| `total_note` | text | "and more" where the list goes on past what was read. Else empty |
| `empty` | text | What a view says in place of an empty table. Empty where there are rows |
| `rows` | list of `GroupRow` | The addresses of this group, one row each, in the order shown; may be empty |

- `role`: "(yours, kept by someone else)" for `held-for-you`; "(theirs, kept by you)" for
  `held-by-you`.
- `party_heading`: "Kept by" for `held-for-you`; "Belongs to" for `held-by-you`.
- `empty`: "Nothing is held for you" or "You hold nothing for others", with " among what
  was read" added where the list goes on. It is always empty for the user's own group.
- `total` is of the rows that were read. For the user's own group it is "not answered"
  where the issuer's contract keeps the balances and did not answer.
- Rows of the user's own group: the balance, then the sub-accounts by kind and tag. Rows of
  the other two groups: by the other account, then waiting payments first, then kind and tag.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1715`

#### `group` (client plugin constants)

The three groups. The values of `Group.id` and `Figure.id`.

| Constant | Value | Meaning |
|---|---|---|
| `YOURS` | `"yours"` | Trustee and beneficiary are the user: the balance and the sub-accounts |
| `HELD_FOR_YOU` | `"held-for-you"` | The user is the beneficiary; another account is the trustee |
| `HELD_BY_YOU` | `"held-by-you"` | The user is the trustee; another account is the beneficiary |

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1620`

#### `GroupRow` (client plugin type)

One address of a token the user is a party of, as a view shows it.

Used by: `Group.rows`, `Groups.balance`.

| Member | Type | Meaning |
|---|---|---|
| `address` | `Address` | The address this row is of: who holds the amount, for whom, under which type and tag |
| `key` | text | `trustee/beneficiary/kind/tag`: the row's key among the token's rows |
| `what` | text | A `row` value |
| `party` | text | The other account of the address. Empty for the user's own |
| `name` | text | What the address is for |
| `memo` | text | A waiting payment's memo, whole and as written. Empty otherwise |
| `amount` | decimal text | What is at that address now, with the token's decimal places; "0.0000" for a row kept open |
| `figure` | text | The amount, grouped |
| `note` | text | Words that stand where an action would, or beside the actions. May be empty |
| `detail` | list of text | More sentences about the row. A view shows them under the row |
| `marks` | list of `Mark` | The row's terms and state as small marks |
| `actions` | list of `RowAction` | What the terms let this user do |
| `more` | list of `RowAction` | Other actions, which a view keeps a step away |
| `names` | list of text | The accounts written `@name` in the row's words |

- `party` is the trustee under "held for you" and the beneficiary under "held by you".
- `name` examples: "Balance"; a sub-account's name; "Fuel"; "Payment · waiting"; for a
  waiting payment with a memo, the memo's first 18 characters and " · waiting"; "Holding ·
  type 16" for any other escrow, or its tag where that is a name ("deal-7 · type 20").
- For fuel, where a `FuelSaid` was given, `amount` and `figure` are the credit and what
  waits together, and `detail` says each part.
- `note` examples: "only @fuel moves it" (fuel, where the network names `fuel` as billing); a sentence that the row is frozen; a sentence
  that the token is cancelled. A frozen row and a row of a cancelled token have no
  `actions`.
- `actions` labels: "Claim", "Accept <token>'s terms to claim", "Send back", "Take back",
  "Take back all", "Withdraw", "Withdraw part", "Deposit more", "Add fuel", "Put in", "Take
  out". A sub-account whose tag is no name's code is shown by its decimal number, with the
  same buttons.
- `more` labels: "Place a standing order", "Withdraw my standing order", and for the
  token's issuer "Freeze", "Unfreeze", "Take as issuer".
- `names` holds the accounts written `@name` in `note`, in `detail`, and in the `text` of
  the row's `marks`.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1672`; filled at
`packages/user/Tokens/client-plugin/src/show.rs:2241`

#### `row` (client plugin constants)

What a row is. The values of `GroupRow.what`.

| Constant | Value | Meaning |
|---|---|---|
| `BALANCE` | `"balance"` | The user's own balance |
| `SUB` | `"sub"` | A sub-account of the user's own |
| `WAITING` | `"waiting"` | A waiting transfer (kind 1) |
| `FUEL` | `"fuel"` | What the billing service holds for the account to pay with |
| `HOLDING` | `"holding"` | Any other escrow |

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1630`

#### `Mark` (client plugin type)

A row's term or state as a few plain words.

Used by: `GroupRow.marks`.

| Member | Type | Meaning |
|---|---|---|
| `text` | text | "Kept when empty", "Frozen", "Your standing order" |
| `tone` | text | `"plain"`, `"frozen"` (a warning) or `"order"` (a standing order) |

Other texts: "What others send lands", "What others send waits for you", "You may
withdraw", "You and @bob may withdraw", "Only @bob may withdraw", "Anyone may deposit", "All
or nothing", "@bob's standing order".

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1663`; made at
`packages/user/Tokens/client-plugin/src/show.rs:2153`

#### `TokenFigures` (client plugin type)

A token in the list of the user's tokens, with the totals of its three groups.

Used by: `figures(fuel, page)` lists it, by token number. For the wallet's own view.

| Member | Type | Meaning |
|---|---|---|
| `token` | `TokenInfo` | The token the figures are of, with its public details |
| `token_name` | text | The token as it is called |
| `route` | text | `/token/<id>` |
| `figures` | list of `Figure` | Always three: yours, held for you, held by you, in this order |
| `waiting` | bool | Something waits for the user to claim |
| `to_claim` | text | Of a token not accepted with something waiting: what waits. Else empty |
| `status` | text | "cancelled, to be removed" for a cancelled token. Else empty |
| `names` | list of text | The accounts written `@name` in `to_claim` |

The totals are of the rows the plugin's tables hold, kept current by events. They can
differ from `Groups`, which reads the node.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1808`; filled at
`packages/user/Tokens/client-plugin/src/show.rs:2003`

#### `Figure` (client plugin type)

One of a token's three totals.

Used by: `TokenFigures.figures`.

| Member | Type | Meaning |
|---|---|---|
| `id` | text | A `group` value |
| `label` | text | "Yours", "Held for you", "Held by you" |
| `figure` | text | The total, grouped, with the token's places: "222.4500" |
| `zero` | bool | The total is zero |

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1794`

---

**Forms and links**

#### `Draft` (client plugin type)

What a person fills in for one command. The members a person types are text as typed.
`form(draft)` says what to ask and what is wrong; `place(draft)` does the command.

Used by: argument of `form`, `place`, `link_to`; member of `Form`, `RowAction`, `Linked`.

| Member | Type | Meaning |
|---|---|---|
| `kind` | text | A `draft` value: which command |
| `token` | u32 | The token's number, where a row gave it. 0: `token_text` is read |
| `token_text` | text | The token as typed: what it is called ("psi", "alice.gold", "alice.#3") or its number ("3", "#3"). Read only while `token` is 0 |
| `account` | text | The other account, as typed |
| `beneficiary` | text | `deposit-for`: the account that will own the deposit |
| `amount` | text | The amount, as typed |
| `memo` | text | The memo: at most 80 bytes |
| `name` | text | A sub-account's name. For `create`: the issuer's name of the new token |
| `other` | text | `move`: the name of the sub-account moved to |
| `type_text` | text | A keeper's kind of account, as typed: "16" to "255" |
| `tag` | text | The tag of an escrow or of a waiting transfer, AS TEXT: what a person typed or a row gave (`tag_text` of the row's address: nothing, the name of the user's own sub-account, or the number's decimal digits). Read with `typed_tag`: a word is refused where the address is not the user's own sub-account |
| `each` | text | A standing permission's most per payment, as typed |
| `total` | text | A standing permission's most in any `days` days, as typed |
| `days` | text | The number of days, as typed: "1" to "366" |
| `option` | text | One more word. Its meaning depends on `kind` |
| `second` | text | Another word. Its meaning depends on `kind` |
| `from` | `Address` | The address moved from, where a row gave it |
| `to` | `Address` | The address moved to, where a row gave it |
| `require_ack` | bool | `send`: the transfer waits for the receiver even where it would land |
| `from_now_on` | bool | The view wants the form to offer a remembered choice |
| `fixed` | optional list of text | The members a link asked for, which the user does not edit |

- `account` is, by kind: the receiver (`send`), the keeper (`deposit`, `withdraw`), the app
  (`allow`, `revoke`), the account taken from or frozen (`take`, `freeze`), or the other
  party of a waiting transfer (`accept`, `decline`, `cancel`).
- `option` is, by kind: keep `y`/`n` (`new-account`), a `state` value (`token-state`), `on`
  or `off` (`watch`, `freeze`, `order`), a
  number of decimals (`create`), a setting's name (`flag`), an offer's terms as a number or
  `none` (`offer`), `destroy` or `keep` (`take`), a `between` value (`between`), a `claim`
  value (`accept`, `decline`), an image's type (`icon`, written by `form`).
- `second` is, by kind: the most that may exist (`create`),
  a file's name (`icon`), `on` or `off` (`flag`), what the row held when it was read
  (`between`).
- `fixed` names members by the names `Draft::set` takes: `token`, `account`, `beneficiary`,
  `amount`, `memo`, `name`, `other`, `type`, `tag`, `each`, `total`, `days`, `option`,
  `second`. Absent: an ordinary form. `place` does not enforce it.
- `Draft::of(kind)` makes an empty draft of a kind. `get(name)` and `set(name, value)` read
  and write a typed member by its field name. Setting `token` also sets the number `token`
  to 0, so that what was typed is read again.
- In a `move` draft, an empty `name` or `other`, or "-", stands for the user's own balance.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1210`; read at
`packages/user/Tokens/client-plugin/src/ticket.rs:752` and
`packages/user/Tokens/client-plugin/src/plugin.rs:2665`

#### `draft` (client plugin constants)

The kinds of `Draft`. "Asks" lists the fields of the form, in order, by `Field.name`. "From
a row" means the draft is made by the plugin (a `RowAction`) and not typed.

| Constant | Value | Asks | Does |
|---|---|---|---|
| `SEND` | `"send"` | account, amount, token, memo | Placed, it runs the method `send` |
| `BURN` | `"burn"` | amount, token, memo | Placed, it runs the method `burn` |
| `DEPOSIT` | `"deposit"` | amount, token, account, type, memo | Placed, it runs the method `deposit` |
| `DEPOSIT_FOR` | `"deposit-for"` | as `deposit`, with beneficiary after account | Placed, it runs the method `deposit_for` |
| `WITHDRAW` | `"withdraw"` | amount, token, account, type, tag | Placed, it runs the method `withdraw` |
| `ACCEPT` | `"accept"` | nothing, or memo | Placed, it runs the method `accept` |
| `DECLINE` | `"decline"` | nothing, or memo | Placed, it runs the method `decline` |
| `CANCEL` | `"cancel"` | nothing, or memo | Placed, it runs the method `cancel` |
| `ACCEPT_ALL` | `"accept-all"` | nothing | Placed, it runs the method `accept_all` |
| `TOKEN_STATE` | `"token-state"` | token | Placed, it runs the method `set_token_state` |
| `WATCH` | `"watch"` | token | `watch`; no transaction |
| `CREATE` | `"create"` | name, option, second | Placed, it runs the method `create_named` |
| `MINT` | `"mint"` | amount, token, memo | Placed, it runs the method `mint` |
| `TAKE` | `"take"` | amount, token, account, memo | Placed, it runs the method `take` |
| `FREEZE` | `"freeze"` | token, account | Placed, it runs the method `freeze` |
| `FLAG` | `"flag"` | token, option, second | Placed, it runs the method `set_flag` |
| `ICON` | `"icon"` | token, second | nothing: the view calls `set_icon` |
| `REMOVE_ICON` | `"remove-icon"` | token | Placed, it runs the method `remove_icon` |
| `ACCEPT_TOKEN` | `"accept-token"` | token | Placed, it runs the method `accept_token` |
| `NEW_ACCOUNT` | `"new-account"` | name, token, amount, option | Placed, it runs the method `create_sub_account` |
| `PUT_IN` | `"put-in"` | name, token, amount | Placed, it runs the method `sub_deposit` |
| `TAKE_OUT` | `"take-out"` | name, token, amount | Placed, it runs the method `sub_withdraw` |
| `MOVE` | `"move"` | name, other, token, amount | see below |
| `OFFER` | `"offer"` | token, type, option | Placed, it runs the method `set_offer` |
| `ALLOW` | `"allow"` | account, token, each, total, days | `allow`; no transaction |
| `REVOKE` | `"revoke"` | account, token | `revoke`; no transaction |
| `REVOKE_PAYMENT` | `"revoke-payment"` | account, token | `revoke_payment`; no transaction |
| `BETWEEN` | `"between"` | amount, memo | `transfer` or `deposit` |
| `ORDER` | `"order"` | nothing | `set_order` |

- `ACCEPT`, `DECLINE`, `CANCEL`: from the row of a waiting transfer. `token`, `account` (the
  other party) and `tag` are the row's. Where the row is of a token's groups, `option` is a
  `claim` value (for `CANCEL`: `between::TAKE_BACK`), and a memo is asked.
- `ACCEPT_ALL`: `token` 0 means the waiting transfers of every token; else of that token.
  The form is the approval: its title says how many transfers and the total of each token.
- `CREATE`: `name` is what the issuer calls the token (1 to 18 small letters, digits and
  hyphens, a letter first, no two hyphens together; capitals typed are read as small
  letters), `option` the number of decimal places (0 to 8), `second` the most that may exist.
- `TAKE`, `FREEZE`: the address is `from` where a row gave it; else the own balance of
  `account`, which is then asked. `TAKE` with `option` "keep" moves into the issuer's own
  balance; with "destroy" or nothing it destroys. `FREEZE` needs `option` "on" or "off".
- `ICON`: `form` writes the image's type into `draft.option` from the file's name (.png,
  .jpg, .webp). The view reads the file and calls `set_icon` with `draft.token` and
  `draft.option`.
- There is no kind that names a token its issuer created without a name: the method
  `set_issuer_name` exists, and no form runs it (see Open questions).
- `MOVE`, typed: from the sub-account `name` to the sub-account `other`. From rows: `from`,
  `to` and `token` are given and only the amount is asked; both addresses must have the user
  as beneficiary.
- `REVOKE_PAYMENT`: `to` is the destination, from the row.
- `BETWEEN`: from a row of a token's groups. One of `from` and `to` is the user's own
  balance and the other is the row's address. `option` is a `between` value. `second` is
  what the row held when it was read: the most a withdrawal may be.
- `ORDER`: from a row. `from` is the address; `option` is "on" or "off". It moves nothing.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1339`; the forms are at
`packages/user/Tokens/client-plugin/src/ticket.rs:784`

#### `between` (client plugin constants)

What a `between` draft is. The values of `Draft.option` for the kind `between`.

| Constant | Value | Meaning |
|---|---|---|
| `WITHDRAW` | `"withdraw"` | Out of what another account holds for the user, into their balance |
| `TAKE_BACK` | `"take-back"` | Out of what the user holds for another account, into their balance |
| `DEPOSIT` | `"deposit"` | From the user's balance into the row's address |
| `FUEL` | `"fuel"` | From the user's balance into the account's fuel (see `FuelSaid`) |

`TAKE_BACK` is also the `option` of the `cancel` draft that a waiting payment's row gives.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1436`

#### `claim` (client plugin constants)

What an `accept` or `decline` draft says of itself, where it comes from a row of a token's
groups. The values of `Draft.option` for those kinds.

| Constant | Value | Meaning |
|---|---|---|
| `CLAIM` | `"claim"` | The token is accepted: the payment is claimed |
| `TERMS` | `"terms"` | The token is not accepted: accepting it and the claim are one transaction |
| `SEND_BACK` | `"send-back"` | The payment is sent back to its sender |

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1450`

#### `Form` (client plugin type)

A command as a view lays it out. A view asks for it again whenever the draft changes.

Used by: `form(draft)` and `accept_all_form(token)` return it.

| Member | Type | Meaning |
|---|---|---|
| `kind` | text | The draft's kind |
| `title` | text | The form's heading |
| `fields` | list of `Field` | What is asked, in order |
| `note` | text | What the command is, in a sentence or two. May be empty |
| `caution` | text | What a person should read before pressing. May be empty |
| `problem` | text | Why this cannot be done at all. Empty: it can |
| `action` | text | The button's words: "Send" |
| `doing` | text | While it runs: "Sending" |
| `done` | text | When it is done: "Sent" |
| `failed` | text | When it failed: "Could not send" |
| `ready` | bool | `place(draft)` would be sent |
| `draft` | `Draft` | The draft, completed |
| `offers` | list of `RowAction` | What may be offered beside the button |
| `names` | list of text | The accounts written `@name` in the form's sentences |
| `asks` | optional text | For a draft a link fixed: what is asked, in a sentence |
| `decline` | optional text | For such a draft: the word of the button that does not do it |

- `problem` examples: nobody is signed in; there is no such token; there is no form of that
  kind. Where it is set, a view shows it in place of the fields.
- `ready` is true when `problem` is empty, every field that must be filled is filled, no
  field has a problem, and the token (where the kind has one) was found.
- `draft` is the draft that was given with the token's number filled in and each amount
  rewritten as decimal text with the token's places. A view gives this draft to `place`.
- `offers` is empty unless the draft said `from_now_on`. Today the one offer is "Always
  accept <token>", on an `accept` form, where the user's `state` for the token is `ask`.
- `names` covers `title`, `note`, `caution`, `problem` and `asks`.
- `asks` example: "@storeapp asks you to pay. Nothing is sent until you press Pay."
  `action` is then the word of the button that does it ("Pay 12.5000 psi") and `decline` the
  other ("Decline", "Cancel"). Both are absent for an ordinary form.
- A form refuses an amount for being more than the user has only while the plugin's tables
  are live and current; the sentence then names the block ("You have 1,204.5000 as of block
  120."). Otherwise the command goes to the chain, and the chain's refusal is the answer.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1497`; filled at
`packages/user/Tokens/client-plugin/src/ticket.rs:752`

#### `Field` (client plugin type)

One thing a form asks for.

Used by: `Form.fields`.

| Member | Type | Meaning |
|---|---|---|
| `name` | text | The typed member of `Draft` it goes to (`Draft::set`) |
| `label` | text | The field's label: "To", "Amount", "Token", "Memo (optional)" |
| `unit` | text | What stands after the figure: the token's name. May be empty |
| `value` | text | What the field opens with: what the draft holds, else a default |
| `placeholder` | text | What an empty field shows: "1,250.5000". May be empty |
| `problem` | text | What is wrong with what it holds. Empty: nothing |
| `optional` | bool | It may be left empty |
| `choices` | list of `Choice` | Values to choose among. May be empty |
| `fixed` | optional bool | `true`: a link asked for it. The view does not let it be edited |

- An empty field that must be filled has no `problem`: the form is just not `ready`.
- `choices` is filled for the `token` field of the forms that spend from the user's
  balance (`send`, `burn`, `deposit`, `deposit-for`, `new-account`, `put-in`): the tokens
  the user has some of.
- `fixed` is absent for a field the user edits.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1471`

#### `Choice` (client plugin type)

One value a field offers.

Used by: `Field.choices`.

| Member | Type | Meaning |
|---|---|---|
| `value` | text | What is written into the field |
| `label` | text | What the choice says: "psi · 1,204.5000" |

For a token, `value` is what the token is called (`TokenInfo.label`: "psi", "alice.gold",
"alice.#7"), or its number where the plugin has no label for it.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1462`

#### `Typed` (client plugin type)

An amount as a person typed it, read.

Used by: `amount_typed(text, token)` returns it.

| Member | Type | Meaning |
|---|---|---|
| `amount` | text | The amount as decimal text ("0.1000"). Empty while there is a problem |
| `text` | text | The same, grouped: "1,000.5000" |
| `units` | text, digits | The amount in the smallest unit. Empty where the places are not known |
| `zero` | bool | The amount is zero |
| `problem` | text | Why it is not an amount. Empty: it is one |

- ".1" and "0.1" are the same. A comma only groups thousands ("1,000.5"); a comma anywhere
  else is a problem.
- With `token` 0 the places are not known: `amount` is the number as typed with a leading
  zero added where needed ("0.1"), and `units` is empty.
- More decimal places than the token has is a problem.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1960`; filled at
`packages/user/Tokens/client-plugin/src/show.rs:326`

#### `Linked` (client plugin type)

What one of the wallet's own web addresses asks for. The address is given as its path
(`route`) and what follows the `?` (`query`).

Used by: `link(route, query, root)` returns it.

| Member | Type | Meaning |
|---|---|---|
| `what` | text | A `link` value. Empty: not an address the wallet reads |
| `draft` | `Draft` | The form the address opens, filled in with what the address gave |
| `problem` | text | Why the address is not what it claims to be. Empty: it is |
| `user` | text | `permission`: the account the app says it asked about. Empty: none |
| `back` | text | Where to go afterwards: an `https` address. Empty: nowhere |
| `back_refused` | bool | The address named a place to go back to, and it is not followed |
| `back_note` | text | What a view says of where the user is afterwards |
| `user_note` | text | `permission` asked about another account than the one signed in |
| `names` | list of text | The accounts written `@name` in `back_note` and `user_note` |

- `draft`: for `send` and `invoice` a `send` draft; for `permission` an `allow` draft; for
  `deposit` and `withdraw` a draft of that kind. A page that is no form (`home`, `receive`,
  `request`, `history`, `settings`, `issuer`) has an empty draft. For `token`,
  `draft.token` is the token's number.
- In a `send` link each part is kept only if it is well formed; the rest is dropped and the
  user fills it in. An `invoice` must name who is paid, the token and an amount above zero.
- `invoice`, `permission`, `deposit` and `withdraw` set `draft.fixed`. In a keeper's link
  (`deposit`, `withdraw`) the amount stays the user's to change.
- `problem` examples: "It does not say which token."; "That is not an address the wallet
  reads." (with `what` empty). With a problem nothing else of the link is shown.
- `back` is followed only where the link's `return` is an `https` page of the site of the
  account the link is of (who is paid, the keeper, the app): the host `<account>.<root>`.
  The text of a return address that is refused is in no member.
- `back_note` examples: "Afterwards you go back to @storeapp."; "Afterwards you stay in
  your wallet."; a sentence that a return was asked for and is not followed. It is set only
  for the four kinds that ask for a payment.
- `user_note` is empty unless a `permission` link names a `user` that is not the signed-in
  account. Nothing is allowed from the form then; the view offers to switch accounts.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1977`; filled at
`packages/user/Tokens/client-plugin/src/show.rs:1523`

#### `link` (client plugin constants)

The values of `Linked.what`, each with the address it stands for, and two limits.

| Constant | Value | Address |
|---|---|---|
| `SEND` | `"send"` | `/send?to=&token=&amount=&memo=` |
| `INVOICE` | `"invoice"` | `/invoice?to=&token=&amount=&memo=&return=` |
| `DEPOSIT` | `"deposit"` | `/deposit?custodian=&kind=&token=&amount=&return=` |
| `WITHDRAW` | `"withdraw"` | `/withdraw?` with the same parts as `/deposit` |
| `PERMISSION` | `"permission"` | `/permission-request?` (parts below) |
| `HOME` | `"home"` | `/`: the first screen |
| `RECEIVE` | `"receive"` | `/receive`: the account name to give to whoever pays |
| `REQUEST` | `"request"` | `/request`: making a `/send` link (`link_to`) |
| `HISTORY` | `"history"` | `/history`: the activity of every token |
| `TOKEN` | `"token"` | `/token/<id>`, or `/token?token=<what it is called>`: one token |
| `SETTINGS` | `"settings"` | `/settings`: the permissions given to apps |
| `ISSUER` | `"issuer"` | `/issuer`: the tokens the user issues |

| Constant | Value | Meaning |
|---|---|---|
| `MAX_DAYS` | `366` (u32) | The most days a permission request may name |
| `FIRST_KEEPER_KIND` | `16` (u8) | From this kind up, a trustee gives a kind its meaning |

- The parts of a permission link: `app=&token=&each=&total=&days=&user=&return=`.
- In a link a token (`token=`) is its number, or what it is called ("psi",
  "mybank.usd-savings", "alice.#3", "#3"), in either case; the plugin keeps it in small
  letters and the form finds the token by it, as it does for what a person types.
- A `/deposit` or `/withdraw` link with a `kind` below 16 is answered with a problem.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:2017`

---

**What other apps ask**

Another app's plugin can ask the wallet for something only the user can decide. The wallet
records the request, the wallet's own view shows it, and the user decides there. Until then
the asking plugin gets the failure kind `needs-user` and asks again later.

#### `Asking` (client plugin type)

One request another app made, as the wallet's own view lists it.

Used by: `decisions(page)` lists it. For the wallet's own view.

| Member | Type | Meaning |
|---|---|---|
| `id` | text | The request's id: 32 hex digits, random |
| `app` | text | The app whose plugin asked |
| `origin` | text | The app whose view started the request |
| `what` | text | A `what` value |
| `status` | text | A `decision` value |
| `token_id` | u32 | The token. 0 for a request that names none (`balances`) |
| `token` | text | The token's label. Empty for `balances` |
| `each` | text | A permission's most per payment |
| `total` | text | A permission's most in any `days` days |
| `days` | u32 | The number of days |
| `asked_at` | u64 | When it was asked: seconds since 1970 |
| `asked_of` | optional text | The account the request was asked of |
| `decide_by` | optional u64 | Until when it can be decided: seconds since 1970 |
| `amount` | optional decimal text | For a `payment`: the amount. Absent otherwise |

- `each`, `total`, `days`: for a `permission` request they are what the app asked for while
  it waits, and what the user set once it is allowed. For the other kinds they are empty
  and 0.
- `decide_by` is `asked_at` plus 86,400 seconds (`DECIDE_WITHIN`) for `permission` and
  `balances`, and plus 900 seconds (`PAYMENT_WITHIN`) for `payment` and `accept`. After it,
  `status` is `expired`.
- Only requests asked of the signed-in account are listed.
- A decided `balances` request leaves the list at once (the answer is in `readers`). A
  decided `permission` request stays until the app that asked has heard the decision.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:872`; filled at
`packages/user/Tokens/client-plugin/src/plugin.rs:694`

#### `what` (client plugin constants)

The kinds of request another app makes. The values of `Asking.what` and `Requested.what`.

| Constant | Value | Meaning | Asked with |
|---|---|---|---|
| `PERMISSION` | `"permission"` | A standing permission to take payments | `request_permission` |
| `BALANCES` | `"balances"` | The read grant (see `read`) | `request_read` |
| `DEPOSIT` | `"deposit"` | A reserved name. No request is recorded under it | nothing |
| `PAYMENT` | `"payment"` | One movement of the user's tokens to an address | `request_payment` |
| `ACCEPT` | `"accept"` | The user's acceptance of a token they do not hold yet | `accept_into` |

A view shows the kinds it knows and treats any other as a request it cannot show, never as
a payment.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:912`

#### `decision` (client plugin constants)

The state of a request in the list of `decisions`. The values of `Asking.status`.

| Constant | Value | Meaning |
|---|---|---|
| `WAITING` | `"waiting"` | The user has not decided |
| `ALLOWED` | `"allowed"` | The user allowed it |
| `DECLINED` | `"declined"` | The user declined it |
| `EXPIRED` | `"expired"` | It was not decided before `Asking.decide_by`: it can no longer be |
| `OVERTAKEN` | `"overtaken"` | The app that asked withdrew it (`cancel_request`) |

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:943`

#### `decide_failure` (client plugin constants)

The failure kinds that only `decide`, `decide_standing` and `cancel_request` have. The text
after the kind is the sentence for a person.

| Constant | Value | Meaning |
|---|---|---|
| `DECIDED` | `"decided"` | The request was decided already, or is not waiting any more |
| `EXPIRED` | `"expired"` | Its time to be decided has passed |
| `NOT_THE_ASKER` | `"not-the-asker"` | `cancel_request` by anybody but the app that asked |

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:959`

#### `DECIDE_WITHIN`, `PAYMENT_WITHIN`, `MAX_WAITING`, `MAX_BACK` (client plugin constants)

| Constant | Value | Meaning |
|---|---|---|
| `DECIDE_WITHIN` | `86_400` (u64) | Seconds a `permission` or `balances` request waits |
| `PAYMENT_WITHIN` | `900` (u64) | Seconds a `payment` or `accept` request waits (see below) |
| `MAX_WAITING` | `8` (usize) | The most requests of one app that wait for one user at a time |
| `MAX_BACK` | `512` (usize) | The longest return path a request records, in bytes |

`PAYMENT_WITHIN` is also how long an approval waits for the app that asked to use it.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:970`

#### `Requested` (client plugin type)

One request, in full, as the wallet's own view is given it by its id. Everything an approval
screen shows comes from this record.

Used by: `request(id)` returns it. For the wallet's own view only.

| Member | Type | Meaning |
|---|---|---|
| `id` | text | The request's id |
| `asker` | text | The app whose view started it |
| `sender` | text | The app whose plugin sent it |
| `user` | text | The account it was made as |
| `what` | text | A `what` value |
| `token` | u32 | The token. 0 for a request that names none |
| `amount` | decimal text | `payment`: the amount, exactly as the action will carry it |
| `units` | text, digits | `payment`: the same in the smallest unit. Empty otherwise |
| `from` | `Address` | `payment`: where from. An address whose beneficiary is the user |
| `to` | `Address` | `payment`: where to |
| `memo` | text | `payment`: the memo |
| `standing` | optional `Limits` | A standing permission: asked for, or given (below) |
| `made` | u64 | When it was asked: seconds since 1970 |
| `expires` | u64 | Until when it stands: seconds since 1970. 0: no time was recorded |
| `state` | text | A `request_state` value |
| `first_time` | bool | The user never approved anything here for this asker, sender, destination |
| `first_approved` | optional u64 | When the user first did: seconds since 1970 |
| `back` | optional text | Where to go back. Present only once decided |

- `asker` and `sender` are the same when one app did both. Both come from the host that
  delivers calls between plugins; neither is an argument the asking app passes.
- `standing`, while `state` is `pending`: the limits the asker proposed, if it proposed
  any. Once decided: the limits the user gave with the decision; absent where none was given
  (one payment approved, or the request declined).
- `first_time` and `first_approved` are read from the table `Approved`, which is written
  only by an approval in the wallet's own view. `first_approved` is absent while
  `first_time` is true.
- `back` is a path on the asker's own site (it begins with `/`), or empty where the host
  returns by itself. It is absent while `state` is `pending`.
- A decided request still answers until it expires or its asker has used it.
- For a request that is no payment, `amount` and `memo` are empty and `from` and `to` have
  all members empty.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:526`; filled at
`packages/user/Tokens/client-plugin/src/plugin.rs:946`

#### `request_state` (client plugin constants)

The values of `Requested.state`.

| Constant | Value | Meaning |
|---|---|---|
| `PENDING` | `"pending"` | Not decided |
| `APPROVED` | `"approved"` | The user approved it (`decision::ALLOWED`) |
| `DECLINED` | `"declined"` | The user declined it |

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:587`

#### `NO_REQUEST` (client plugin constants)

| Constant | Value |
|---|---|
| `NO_REQUEST` | `"no-request"` |

The one failure kind of `request`, `decide` and `decide_standing` for an id under which
nothing can be shown or decided here and now: never asked, used, expired, withdrawn, asked
of another account, or nobody signed in. The message begins `no-request: `.
`is_no_request(error)` tests for it.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:611`

#### `Back` (client plugin type)

Where the user goes after a decision.

Used by: `decide(id, allow)` and `decide_standing(id, each, total, days)` return it.

| Member | Type | Meaning |
|---|---|---|
| `back` | text | A path on the asking app's own site (it begins with `/`). Empty: nowhere |

`back` is empty where the request recorded no path, and where the host took the path and
returns the user by itself. A view that gets a path goes there.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:599`; filled at
`packages/user/Tokens/client-plugin/src/plugin.rs:840`

#### `Limits` (client plugin type)

The limits of a standing permission, as asked for or as given.

Used by: optional argument `standing` of `request_payment`; `Requested.standing`; member of
the tables `Asked` (`given`) and of `PaymentAsked` (`standing`).

| Member | Type | Meaning |
|---|---|---|
| `each` | text | The most one payment may be |
| `total` | text | The most all payments may be in any `days` days |
| `days` | u32 | The number of days: 1 to 366 |

As given, `each` and `total` are decimal text with the token's places. As asked, they are
the text the app passed.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:510`

#### `accepting` (client plugin constants)

What `accept_into(token, back)` answers.

| Constant | Value | Meaning |
|---|---|---|
| `HELD` | `"held"` | The user has accepted the token already. Nothing was added |
| `ADDED` | `"added"` | The user approved; the wallet added its `accept` action to the transaction |
| `DECLINED` | `"declined"` | The user declined, for this request only |

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:930`

#### `read` (client plugin constants)

The answers about the *read grant*: the user's permission for one app to read, on this
device, their balances, what waits for them to accept, and which tokens they have accepted or
rejected.

| Constant | Value | Meaning |
|---|---|---|
| `GRANTED` | `"granted"` | Answer of `request_read`: the user let the app read |
| `REFUSED` | `"refused"` | Answer of `request_read`: the user said no |
| `NOT_GRANTED` | `"not-granted"` | The failure kind of a read made without the grant |

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:665`

#### `BalanceReader` (client plugin type)

An app the signed-in user decided about for the read grant.

Used by: `readers(page)` lists it. `forget_reader(app)` removes one; the app is then asked
about again.

| Member | Type | Meaning |
|---|---|---|
| `app` | text | The account name of the app the user allowed to read their balances |
| `allowed` | bool | True: the user let it read. False: the user said no |

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:974`

#### `StandingPermission` (client plugin type)

What the user lets one app take from their balance without being asked each time: one app,
one token, at most `each` a payment and `total` in any `days` days. It is kept on this
device only; the chain holds nothing of it.

Used by: `permissions(page)` and `payment_permissions(page)` list it; `my_permission(token)`
returns the calling app's own, or nothing.

| Member | Type | Meaning |
|---|---|---|
| `app` | text | The account name of the app that may take payments; it is also who is paid |
| `token_id` | u32 | The token's number |
| `token` | text | The token's label |
| `each` | decimal text | The most one payment may be |
| `total` | decimal text | The most all payments may be in any `days` days |
| `days` | u32 | The number of days |
| `taken` | decimal text | What the app took in the last `days` days |
| `left` | decimal text | What it may still take now |
| `since` | u64 | When the permission was given: seconds since 1970 |
| `payments` | list of `StandingPayment` | The latest payments, newest first; at most 32 |
| `to` | optional `Address` | Where its payments go, when that is not the app's own balance |

- `permissions` lists the permissions whose payments go to the app's own balance: `to` is
  absent. `payment_permissions` lists those given on a payment request, each for one
  destination: `to` is set.
- A permission the plugin cannot read is still listed, with only `app`, `token_id` and
  `token` (and `to`) set, so that it can be taken back. It allows nothing.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:834`; filled at
`packages/user/Tokens/client-plugin/src/plugin.rs:1149`

#### `StandingPayment` (client plugin type)

One payment an app took under a standing permission.

Used by: `StandingPermission.payments`.

| Member | Type | Meaning |
|---|---|---|
| `at` | u64 | When: seconds since 1970 |
| `amount` | decimal text | How much |
| `memo` | text | The payment's memo |

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:819`

---

**What other apps read**

These answers go to another app's plugin, and only under the read grant (see `read`).

#### `UserBalance` (client plugin type)

One line of the user's own balances, as another app is told it.

Used by: `balances_of_user(page)` lists it, by token number.

| Member | Type | Meaning |
|---|---|---|
| `token_id` | u32 | The token's number |
| `label` | text | What the token is called (`TokenInfo.label`) |
| `precision` | u8 | The token's number of decimal places |
| `balance` | decimal text | What the user can spend of it |

- What others hold for the user is not in `balance`.
- The list has one line for each line of the plugin's table of balances, including lines
  whose `balance` is zero (a token only held for the user, or only waiting).

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1001`; filled at
`packages/user/Tokens/client-plugin/src/plugin.rs:4653`

#### `OneBalance` (client plugin type)

The user's own balance of one token, as another app is told it.

Used by: `balance_of_user(token)` returns it.

| Member | Type | Meaning |
|---|---|---|
| `units` | u64 | The amount in the token's smallest unit |
| `text` | text | The same as decimal text |
| `waiting` | u64 or none | What waits for the user to accept: the sum of what was sent to the user of this token and is theirs to take now; 0 where nothing waits. None: the wallet cannot say (it does not hold all that is held for the user) |
| `waiting_text` | text or none | `waiting` as decimal text |

Where the user has no balance of the token, `units` is 0 and `text` is `"0"`, without the
token's decimal places.

`waiting` is one figure and says nothing of who sent it, in how many transfers, or with what
words (gofractally/psibase#3034). It is not part of `units`: the user cannot spend it before
they accept it, in the wallet. Not in it: a transfer the token's issuer froze, one the user has
already decided (its transaction is on its way), what the user sent that waits on somebody
else, and what an app or an account holds for the user otherwise. The live query's
`userBalances(tokens)` and the wallet's own `balancesOf(tokens)` answer the same type.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1057`; filled at
`packages/user/Tokens/client-plugin/src/plugin.rs:4560`

#### `Source` (client plugin type)

One place a token of the user's can be paid from, as another app is told it.

Used by: `sources_of_user(token)` returns a list of it.

| Member | Type | Meaning |
|---|---|---|
| `what` | text | A `source` value |
| `from` | `Address` | The address. All members empty for the user's own balance |
| `name` | text | A sub-account's name (or its tag's decimal digits where the tag is no name). Empty otherwise |
| `amount` | decimal text | What is there |
| `units` | u64 | The same in the smallest unit |
| `whole_only` | bool | It is taken out whole or not at all |

- `from` is what the app then names in `request_payment`.
- Order: the user's own balance first (also when it is 0); then their sub-accounts of the
  token; then what others hold for them.
- Listed of what others hold: only what the user may take out, that is not frozen and not
  empty, and that is held by the calling app itself or under a kind below 16. What another
  app holds for the user is not listed.

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1040`; filled at
`packages/user/Tokens/client-plugin/src/plugin.rs:4581`

#### `source` (client plugin constants)

The values of `Source.what`.

| Constant | Value | Meaning |
|---|---|---|
| `BALANCE` | `"balance"` | The user's own balance |
| `SUB_ACCOUNT` | `"sub-account"` | A sub-account of the user's own. `Source.name` is its name |
| `HOLDING` | `"holding"` | What another account (`Source.from.trustee`) holds for the user |

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1027`

---

**Profiles**

#### `Person` (client plugin type)

What an account says of itself, shown beside the account's name. The data belongs to the
`profiles` service and is read through its plugin.

Used by: `profile_of(account)` returns it, or nothing. For the wallet's own view.

| Member | Type | Meaning |
|---|---|---|
| `account` | text | The account name the profile was asked for |
| `display_name` | text | The name it gave. Empty: none |
| `avatar` | text | Where its picture is served: a path of the profiles site. Empty: none |

Source: `packages/user/Tokens/client-plugin/api/src/lib.rs:1127`

---

**The plugin's own store**

The entries below are the tables the client plugin declares, and the row types they hold.
They are **the plugin's own store, not a contract**: no view receives them, no method
returns them, and their shape may change. They are listed because the plugin's generated
description names them. The host keeps the rows. A *transient* table is filled again each
time the plugin starts; a *persistent* table is kept by the host for this device.

The transient tables mirror the token service's rows for the signed-in user. They are
filled from the answer to one query and kept current by the events that follow it.

#### `table.Token` (row `Token`) (client plugin constants)

Transient. Key: `id`. A token that something of the user's mentions, or that is watched.

| Member | Type | Meaning |
|---|---|---|
| `id` | u32 | The token's number |
| `info` | `TokenInfo` | The token's details |

Source: `packages/user/Tokens/client-plugin/src/state.rs:28`

#### `table.Balance` (row `Balance`) (client plugin constants)

Transient. Key: `token_id`. The user's figures for one token. `BalanceLine` is this row
with the token's details added.

| Member | Type | Meaning |
|---|---|---|
| `token_id` | u32 | The token's number |
| `amount` | decimal text | `BalanceLine.amount` |
| `held_for_me` | decimal text | `BalanceLine.held_for_me` |
| `held_for_others` | decimal text | `BalanceLine.held_for_others` |
| `state` | text | A `state` value |
| `frozen` | bool | `BalanceLine.frozen` |
| `accepted` | bool | `BalanceLine.accepted` |

Source: `packages/user/Tokens/client-plugin/src/state.rs:36`

#### `table.Waiting` (row `Waiting`) (client plugin constants)

Transient. Key: (`token_id`, `creditor`, `debitor`, `tag`). A waiting transfer sent to the
user or by the user. The members have the meaning of the same members of `PendingTransfer`.

| Member | Type |
|---|---|
| `token_id` | u32 |
| `creditor` | text |
| `debitor` | text |
| `tag` | u64 |
| `amount` | decimal text |
| `memo` | text |
| `frozen` | bool |

Source: `packages/user/Tokens/client-plugin/src/state.rs:51`

#### `table.Held` (row `HeldRow`) (client plugin constants)

Transient. Key: (`token_id`, `custodian`, `kind`, `tag`). An escrow the user is the
beneficiary of, other than a waiting transfer. The members have the meaning of the same
members of `Held`.

| Member | Type |
|---|---|
| `token_id` | u32 |
| `custodian` | text |
| `kind` | u8 |
| `tag` | u64 |
| `amount` | decimal text |
| `withdrawable` | bool |
| `whole_only` | bool |
| `frozen` | bool |

Source: `packages/user/Tokens/client-plugin/src/state.rs:69`

#### `table.Sync` (row `Sync`) (client plugin constants)

Transient. Key: `id`. One row: whether what the tables say is current.

| Member | Type | Meaning |
|---|---|---|
| `id` | u8 | The key. The plugin reads the row with the key 0 |
| `user` | text | The signed-in account |
| `block` | u32 | The block the tables are current as of |
| `status` | text | A `sync` value |
| `reason` | text | Why the tables are not live |

Source: `packages/user/Tokens/client-plugin/src/state.rs:88`

#### `table.Request` (row `RequestRow`) (client plugin constants)

Transient. Key: `newest_first`. A command and what became of it.

| Member | Type | Meaning |
|---|---|---|
| `newest_first` | u64 | The largest u64 less `request.id`, so that the newest row comes first |
| `request` | `Request` | The command as the views see it: its id, what it does in words, its status and outcome |

Source: `packages/user/Tokens/client-plugin/src/state.rs:101`

#### `table.Watched` (row `Watched`) (client plugin constants)

Persistent. Key: `token`. A token the wallet shows though the user holds none of it
(`watch(token, on)`).

| Member | Type | Meaning |
|---|---|---|
| `token` | u32 | The token's number |

Source: `packages/user/Tokens/client-plugin/src/state.rs:118`

#### `table.Issued` (row `Issued`) (client plugin constants)

Transient. Key: `token_id`. A token the user issues (one it created). The table holds the
first page of them.

| Member | Type | Meaning |
|---|---|---|
| `token_id` | u32 | The token's number |
| `info` | `TokenInfo` | The token's details |

Source: `packages/user/Tokens/client-plugin/src/state.rs:127`

#### `table.Standing` (row `StandingRow`) (client plugin constants)

Persistent. Key: (`app`, `token_id`). A standing permission whose payments go to the app's
own balance. The chain holds nothing of it.

| Member | Type | Meaning |
|---|---|---|
| `app` | text | The account name of the app the standing permission is given to |
| `token_id` | u32 | The token's number |
| `permission` | bytes | The permission, packed: its limits, when it was given, what was taken |

`permission` is the record `Permission` of `packages/user/Tokens/plugin/src/standing.rs`
in the PSSZ packing. A view reads it as `StandingPermission`.

Source: `packages/user/Tokens/client-plugin/src/state.rs:137`

#### `table.Reader` (row `Reader`) (client plugin constants)

Persistent. Key: (`user`, `app`). The read grant: an app one user was asked about, and the
answer.

| Member | Type | Meaning |
|---|---|---|
| `user` | text | The account that decided |
| `app` | text | The account name of the app granted the read of the user's balances |
| `allowed` | bool | True: the user let it read |

Source: `packages/user/Tokens/client-plugin/src/state.rs:149`

#### `table.Asked` (row `Asked`) (client plugin constants)

Persistent. Key: `id`. A request another app made that the user decides in the wallet's own
view. A view reads it as `Asking` (in a list) or `Requested` (by its id).

| Member | Type | Meaning |
|---|---|---|
| `id` | text | The request's id: 32 hex digits, random |
| `app` | text | The app whose plugin asked (`Requested.sender`) |
| `origin` | text | The app whose view started it (`Requested.asker`) |
| `what` | text | A `what` value |
| `status` | text | A `decision` value |
| `token_id` | u32 | The token. 0 where the request names none |
| `each` | text | `permission`: the most per payment, as asked |
| `total` | text | `permission`: the most in any `days` days, as asked |
| `days` | u32 | `permission`: the number of days, as asked |
| `asked_at` | u64 | When it was asked: seconds since 1970 |
| `user` | optional text | The account it was asked of |
| `decide_by` | optional u64 | Until when it can be decided: seconds since 1970 |
| `payment` | optional `PaymentAsked` | `payment`: exactly what was asked |
| `given` | optional `Limits` | The limits the user gave with the decision |
| `back` | optional text | `accept`: where the user returns after deciding |

`each`, `total` and `days` stay as asked after a decision, because the asking app's next
call is matched against them. What the user gave is in `given`.

Source: `packages/user/Tokens/client-plugin/src/state.rs:177`

#### `PaymentAsked` (client plugin type)

A payment another app asked for: what the user is shown, what an approval covers, and what
the wallet's action will carry. Not a table: the member `payment` of an `Asked` row.

| Member | Type | Meaning |
|---|---|---|
| `amount` | decimal text | How much the app asks the user to pay, with the token's decimal places |
| `units` | u64 | The same in the smallest unit |
| `from` | `Place` | Where from |
| `to` | `Place` | Where to |
| `memo` | text | The app's text for the payment, shown to the user and sent with the transfer; may be empty |
| `standing` | optional `Limits` | The standing permission asked for with it |
| `back` | text | Where the user returns: a path on the asker's site, or empty |

Source: `packages/user/Tokens/client-plugin/src/state.rs:230`

#### `Place` (client plugin type)

An address as a row keeps it. It is `Address` without `name`. Not a table.

| Member | Type | Meaning |
|---|---|---|
| `trustee` | text | The account that holds the amount |
| `beneficiary` | text | The account it is held for |
| `kind` | u8 | The address type, 0 to 255 (0 with the same two accounts and no tag: an own balance) |
| `tag` | u64 | The tag; 0 for none |

Text form, `key()`: `trustee.beneficiary.kind.tag`, the tag in decimal digits, for example
`alice.alice.0.0`.

Source: `packages/user/Tokens/client-plugin/src/state.rs:208`

#### `table.SubName` (row `SubName`) (client plugin constants)

Persistent. Key: `tag`. What this device recorded of a sub-account when it was made
here: its kind.

| Member | Type | Meaning |
|---|---|---|
| `tag` | u64 | The sub-account's tag: its name's code |
| `kind` | u8 | Its kind: 16 or 17 (`sub_account`) |

The name is not kept: it is read back from the tag. The kind is kept because the
chain removes a sub-account of kind 17 when it is emptied, and forgets it.

Source: `packages/user/Tokens/client-plugin/src/state.rs:164`

#### `table.StandingTo` (row `StandingTo`) (client plugin constants)

Persistent. Key: (`app`, `token_id`, `to`). A standing permission given on a payment
request: for one app, one token and one destination.

| Member | Type | Meaning |
|---|---|---|
| `app` | text | The account name of the app the permission to pay a named destination is given to |
| `token_id` | u32 | The token's number |
| `to` | text | The destination as one text: `Place::key()` of `place` |
| `place` | `Place` | The destination |
| `permission` | bytes | The permission, packed as in `table.Standing` |

Source: `packages/user/Tokens/client-plugin/src/state.rs:247`

#### `table.Approved` (row `Approved`) (client plugin constants)

Persistent. Key: (`user`, `asker`, `sender`, `to`). That the user approved something here
for one asker, sender and destination, and when they first did. It is written only by an
approval in the wallet's own view. `Requested.first_time` and `Requested.first_approved`
are read from it.

| Member | Type | Meaning |
|---|---|---|
| `user` | text | The account that approved |
| `asker` | text | The app whose view started the request |
| `sender` | text | The app whose plugin sent it |
| `to` | text | `Place::key()` of the destination. Empty for a request without one |
| `first` | u64 | When the user first approved: seconds since 1970 |

Source: `packages/user/Tokens/client-plugin/src/state.rs:267`

---


## 5. Reference: internal

Nothing in this chapter is a contract. It is how the service is built today, written down
so that the public chapter can be checked and the service maintained. A program outside the
package reads the chain through the actions and the queries of chapter 4, not through these.

### 5.1 Data model: tables, keys, indices

**Tables are implementation, not a contract.** Their layout may change without notice. One
exception is declared in the source: the layout of `AddressTable` is copied in
`rust/psibase/src/services/tokens.rs` (`AddressRow`, `address_key`) for a privileged
service that reads its own row without entering Tokens, and a test holds the copy to the
service's (`service/src/tests.rs:3629`).

General rules of the data model:

- One form for every address: a row of `AddressTable`. There is no separate balance record
  and no table of pending transfers.
- Absent means empty: an address with no row holds nothing.
- Unissued and retired are not rows. They are the token's own numbers (`max_issued`,
  `TotalsTable`), named as addresses.
- Memo and data are in the transfer's log entry and in no other row.
- No per-account total is stored anywhere.
- An action only ever gets a row of an address, a token, an offer or a holder by its whole
  key; lists of those are read by queries only. Two bounded ranges are read by actions:
  the oldest expired entries of the log (at most 2 for a new entry, at most 64 for
  `cleanLog`), and a token's oldest day rows when a day closes (at most 2) or its record
  is swept.
- Three tables are **display indexes** in the node's write-only database: actions write
  them and never read them; no rule depends on them; queries read them.

| Table | No. | Database | Key | A row is |
|---|---|---|---|---|
| `SettingsTable` | 0 | service | (none) | The counter of token numbers |
| `TokenTable` | 1 | service | `id` | A token's record |
| `IconTable` | 2 | service | `token` | A token's icon |
| `AddressTable` | 3 | service | see entry | The amount at one address |
| `OfferTable` | 4 | service | (trustee, token, kind) | A trustee's offer |
| `ByTrusteeTable` | 5 | write-only | see entry | Display index |
| `HolderTable` | 6 | service | (token, account) | The issuer's say on an account |
| `IssuedTable` | 7 | write-only | (issuer, token) | Display index |
| `AcceptedTable` | 8 | write-only | (token, account) | Display index |
| `TotalsTable` | 9 | service | `token` | A token's issued and retired |
| `NameTable` | 10 | service | `token` | A token's name |
| `DayTable` | 11 | service | (token, day) | A token's totals at the close of a day |
| `WordsTable` | 12 | service | `token` | What a token's issuer says it is |
| `MarkTable` | 13 | service | `issuer` | An account's mark |
| `KindNameTable` | 14 | service | (trustee, kind) | A trustee's name for a kind of account it keeps |
| `HalvesTable` | 15 | service | `token` | The two tokens a token stands for |
| `Log` | 100 | service | `seq` | One entry of the history log (written raw, see [The history log](#the-history-log)) |
| `ByAccount` | 101 | service | (account, seq) | Index of the log: an account's entries. No value |
| `ByAccountToken` | 102 | service | (account, token, seq) | Index of the log: an account's entries of one token. No value |
| `ByToken` | 103 | service | (token, seq) | Index of the log: a token's entries, where its issuer keeps a history. No value |
| `PairHead` | 104 | service | (a, b), a < b | The head of a pair's chain: the number of the newest transfer that links the two accounts. Written only where a row's terms have bit 8; removed with the record it names |

(The tables declared with `#[table]` are numbered from 0 with no gap. The log's five are
written raw by `service/src/history.rs` and take 100 to 104, which leaves the declared
ones room.)

#### SettingsTable

The one row of service-wide settings.

**Key.** None (a single row). **Written by.** `init` (creates it), `create*` (the counter).

| Field | Meaning |
|---|---|
| `last_token` | The number of the newest token; 0 before any exists. It only grows, so no number is ever given twice |

Source: `service/src/tables.rs:11`

#### TokenTable

One row per token: its record (`TokenRecord`). Public. Every action of a token reads it
once, first.

**Key.** Primary, the only index: `id`.
**Written by.** `create*`; `setTokenConf`, `setProxies`, `giveUpProxy`,
`cancel` (a setting changed); `transfer`, `mint`, `burn`, `baseTransfer` where the public
totals below change. **Removed by.** `sweep` with `record`.

| Field | Meaning |
|---|---|
| `id` | The token's number |
| `precision` | Decimal places shown, 0 to 8; fixed at creation |
| `flags` | The token's settings: 1 unrecallable, 2 unfreezable, 4 uncancellable, 16 the issuer sees all |
| `proxies` | The groups of actions routed to the issuer's service now |
| `may_proxy` | The groups the issuer may still come to route |
| `issuer` | The account that created the token, for good |
| `max_issued` | The most that may ever be issued |
| `cancelled` | 0: live. Else the time (seconds since 1970) from which anyone may sweep |
| `transfers` | Lifetime count of movements that changed the funds' beneficiary |
| `volume` | The sum of their amounts: one 128-bit number (16 bytes in the row; a sum of 64-bit amounts outgrows 64 bits) |
| `moves` | Lifetime count of custody moves (same beneficiary, other trustee) |
| `moved` | The sum of their amounts: one 128-bit number, likewise |
| `holders` | The accounts whose own balance of the token is not zero |
| `day` | The day (days since 1970) of the last movement that counted |

**Invariants.** `proxies` is within `may_proxy`. `may_proxy` not 0 implies `flags` has 16
and none of 1, 2, 4. Bits 1, 2, 4 of `flags` are never cleared; bit 16 never changes.

The token's name and its icon are not in this row: each is a row of its own (`NameTable`,
`IconTable`), so that the record every transfer reads is no larger for them. In the stored
record `flags`, `proxies` and `may_proxy` are plain bytes; `getToken` answers them as
`TokenSettings` and `Proxies`.

Source: `service/src/tables.rs:52`, `core/src/ledger.rs:35`

#### TotalsTable

One row per token: what was issued and what was retired. A row of its own so that a mint or
a burn does not rewrite the record every transfer reads.

**Key.** `token`. **Written by.** `create*` (zeros); a transfer out of unissued (`issued`
rises) or into retired (`retired` rises); `sweep` (lowers `issued` by what each removed row
held). **Removed by.** `sweep` with `record`.

| Field | Meaning |
|---|---|
| `token` | The number of the token whose supply totals the row holds |
| `issued` | Everything ever minted, in the smallest unit; at most `max_issued` |
| `retired` | Everything ever burned; it only grows |

**Invariants.** The sum of the amounts of all `AddressTable` rows of the token equals
`issued - retired`. Unissued is `max_issued - issued`, never negative.

Source: `service/src/tables.rs:459`, `core/src/ledger.rs:83`; test
`core/src/rules.rs:2743`

#### IconTable

One row per token that has an icon: the handle of an image in the content store (the Files
app, `ipfs`). Public. A row of its own, so that the record every transfer reads is no larger
for it.

**Key.** `token`. **Written by.** `setIcon`. **Removed by.** `removeIcon`; `sweep` with
`record`. **Read by.** `setIcon`, `removeIcon` and queries; no other action touches it.

| Field | Meaning |
|---|---|
| `token` | The number of the token the icon is of. No row: the token has no icon |
| `handle` | The image file's handle: the 36 bytes of its content id (`psibase::PackageHandle`). Always a content id's: `setIcon` refuses others. The service does not know whether the store has the file |

**Size.** The row's value is 41 bytes: one byte, the token's number (4) and the handle (36)
(`service/src/tests.rs:4274`).

A page asks for the image through its own host, at `/proxy/ipfs/ipfs/<the handle as text>`.

Source: `service/src/tables.rs:175`; test `service/src/tests.rs:4183`

#### WordsTable

One row per token whose issuer said what it is (`describe`): three short texts. Public. A
row of its own, so that the record every transfer reads is no larger for it.

**Key.** `token`. **Written by.** `describe`. **Removed by.** `describe` with three empty
texts; `sweep` with `record`. **Read by.** `describe`, the sweep of the record, and
queries; no other action touches it.

| Field | Meaning |
|---|---|
| `token` | The number of the token the words are of. No row: its issuer said none |
| `display_name` | What the issuer calls the token: at most 32 bytes, one line; empty for none |
| `description` | What the token is: at most 60 characters (240 bytes), one line; empty for none |
| `rim` | The words on its coin's rim: at most 16 bytes, one line; empty for none |

The texts are shown beside the token's unique name, never in its place: none is unique.

Source: `service/src/tables.rs` (`WordsRow`), `core/src/ledger.rs` (`Words`); test
`service/src/display_tests.rs`

#### MarkTable

One row per account that has a mark (`setMark`): the handle of an image in the content
store, shown as the back of the coins of the tokens the account issues. Public.

**Key.** `issuer`: the account whose mark it is, so nobody writes another's. **Written
by.** `setMark`. **Removed by.** `removeMark`. **Read by.** those two and queries; no other
action touches it, and the sweep of a token leaves it (a mark is an account's, of no one
token).

| Field | Meaning |
|---|---|
| `issuer` | The account. No row: it has no mark |
| `handle` | The image file's handle: the 36 bytes of its content id. Always a content id's, of a file the store had and of at most 32 KiB when the mark was set. The service does not know what kind of image it is, nor whether the store still has it |

**Size.** The row's value is 45 bytes: one byte, the account (8) and the handle (36).

Source: `service/src/tables.rs` (`MarkRow`); test `service/src/display_tests.rs`

#### KindNameTable

One row per (trustee, kind) the trustee named (`nameKind`). Public.

**Key.** (`trustee`, `kind`): an account names only the kinds of the accounts it keeps.
**Written by.** `nameKind`. **Removed by.** `nameKind` with an empty name. **Read by.**
`nameKind` and queries (`kindNames` walks one trustee's rows, at most 240); no other action
touches it.

| Field | Meaning |
|---|---|
| `trustee` | The account that keeps accounts of this kind |
| `kind` | The kind: 16 to 255 |
| `name` | The name: 1 to 24 bytes, one line |

Source: `service/src/tables.rs` (`KindNameRow`), `service/src/chain.rs` (`kind_names`);
test `service/src/display_tests.rs`

#### HalvesTable

One row per token whose issuer said which two tokens it stands for (`setHalves`). Public.

**Key.** `token`. **Written by.** `setHalves`. **Removed by.** `setHalves` with both 0;
`sweep` with `record`. **Read by.** `setHalves`, the sweep of the record, and queries; no
other action touches it.

| Field | Meaning |
|---|---|
| `token` | The token that stands for the two. No row: it stands for none |
| `a`, `b` | The two tokens' numbers. Never 0, never `token`, never each other. Each was a token when the row was written; one swept since is still named |

**Size.** The row's value is 13 bytes: one byte and three numbers of 4.

Source: `service/src/tables.rs` (`HalvesRow`); test `service/src/display_tests.rs`

#### AddressTable

One row per address that holds something or is kept open: every balance, every escrow,
every transfer that waits (`AddressRow`).

**Key.** Primary, the only index: (`beneficiary`, `token`, `trustee`, `kind`, `tag`).
It starts with the beneficiary and then the token, so "everything of mine" and
"everything of mine in this token" are each one range for a query.
**Written by.** `transfer`, `mint`, `burn`, `baseTransfer` (amounts; opens and removes
rows); `accept`, `create*` (open an own balance); `setState` (arrival bits); `setOrder`,
`baseSetOrder`, `freeze` (orders; `setOrder` may open a row). **Removed by.** A transfer
that leaves a row empty (see the removal rule under Orders); `setOrder` clearing the last
order of an empty escrow; `freeze` unfreezing an empty escrow that nothing else keeps;
`sweep`.

| Field | Meaning |
|---|---|
| `beneficiary` | The account the funds are kept for |
| `trustee` | The account that keeps them |
| `kind` | The address type: 0, 1, or 16 to 255 (2 and 3 are never rows) |
| `token` | The token the amount is of |
| `tag` | The address's tag, one 64-bit number; 0 for none |
| `amount` | What is at the address, in the smallest unit |
| `terms` | What the address is (see Terms); never 0 |
| `orders` | Standing orders and the freeze bit (see Orders) |

**Invariants.** An own-balance row, once made, is never removed except by `sweep`. A row of
kind 1 has terms 67 and a tag that is not 0. A row's `terms` never change, except bits 4
and 16 of an own balance.

**Size.** A stored key of 40 bytes and a value of 40, whatever the address; billed as 117
bytes (`service/src/tests.rs:3904`, `:3739`). The row's layout is copied in the SDK
(`AddressRow`, `address_key`) and held to this one by the test
`the_declared_layout_of_an_address_row_is_this_services` (`service/src/tests.rs:3770`).

Source: `service/src/tables.rs:207`, `service/src/chain.rs:231`,
`core/src/ledger.rs:251`

#### OfferTable

One row per (trustee, token, kind) for which the trustee has a standing offer. Public.

**Key.** (`trustee`, `token`, `kind`). **Written and removed by.** `setOffer`,
`baseSetOffer`; `sweep`.

| Field | Meaning |
|---|---|
| `trustee` | The account that offers to keep funds for others |
| `token` | The number of the token the trustee offers to keep |
| `kind` | The address type offered: 0, or 16 to 255 |
| `terms` | The terms an escrow of that kind opens with; at least one withdraw bit |

Source: `service/src/tables.rs:261`

#### HolderTable

One row per (token, account) for which the issuer recorded an approval or a rejection in
advance of the account's accepting the token.

**Key.** (`token`, `account`). **Written by.** `allowHolder` (1), `denyHolder` (2).
**Removed by.** `forgetHolder`; `sweep`.
**Read by.** `accept` (and by the three holder actions and `sweep` to know what to change).

| Field | Meaning |
|---|---|
| `token` | The number of the token whose issuer made the record |
| `account` | The account the issuer approved or rejected before it accepts the token |
| `holder` | 1 approved, 2 rejected (no row: nothing recorded) |

Source: `service/src/tables.rs:338`

#### NameTable

One row per token its issuer has named. Public. A row of its own, so that the record every
transfer reads is no larger for it. Every member has a fixed size, in the row and in both
keys.

**Keys.** Primary: `token`. Secondary 1: (`issuer`, `name`), which is what makes a
name unique for its issuer, and is how `getNamed` and the query `tokenByName` find a token.
**Written by.** `setName`, `createNamed`. **Removed by.** nothing: the row outlives its
token. When a cancelled token's record is swept the name's row stays, so that the name is
never given again (`setName` and `createNamed` find it used: "the issuer has used this name
before"), and every reader of a token by its name reads the token's record too and finds
none (`getName`, `getNamed`, `tokenByName`).
**Read by.** `setName`, `createNamed`, `getName`, `getNamed` and queries; no other action
touches it.

| Field | Meaning |
|---|---|
| `token` | The number of the token that is named. No row: its issuer has not named it |
| `issuer` | The token's issuer, repeated for the second key |
| `name` | The name, a `TokenName`: the 64-bit code of its text. Never 0. Not checked to be a text's code |

**Size.** The row's value is 21 bytes: one byte, `token` 4, `issuer` 8, `name` 8. As the
node stores it: the row is a key of 15 bytes (the service and the table, 10; the index, 1;
`token` 4) and that value of 21, 36 bytes; its second-key entry is a key of 27 (the same
11; `issuer` 8; `name` 8) and a value of 5 (the row's own key after the service and the
table: the index and `token`), 32 bytes. A name is 68 stored bytes in two entries, measured by
`an_issuer_names_its_token_and_a_page_reads_what_it_is_called`. THAT IS WHAT A SWEPT TOKEN
LEAVES BEHIND, for good. It was paid for by whoever paid for the transaction that gave the
name (the issuer's `setName` or `createNamed`); a sweep frees none of it, so nobody is
charged for it again and nobody is credited.

Source: `service/src/tables.rs:427`; test `service/src/tests.rs:3797`

#### ByTrusteeTable

A display index: the addresses a trustee keeps for somebody else, by trustee. Write-only
database; read by the queries `heldByMe` and `heldBy`.

**Key.** (`trustee`, `token`, `beneficiary`, `kind`, `tag`). No value beyond
the key (an entry is 70 bytes as stored, a key of 40 and a value of 30, by the comment at
`service/src/tests.rs:3736`; not asserted by a test). **Written.** When an `AddressTable` row whose trustee and beneficiary differ is
made; removed when that row is removed.

| Field | Meaning |
|---|---|
| `trustee` | The account whose list the entry is in: the trustee of the address row |
| `token` | The number of the token the address row is of |
| `beneficiary` | The account the trustee keeps the funds for; never the trustee itself |
| `kind` | The address type of that row: 0, 1, or 16 to 255 |
| `tag` | That row's tag; 0 for no tag |

Source: `service/src/tables.rs:296`, `service/src/chain.rs:272`

#### IssuedTable

A display index: the tokens an account issues. Write-only database; read by the query
`issuedTokens`.

**Key.** (`issuer`, `token`). **Written.** Once, when the token is created. **Removed.**
When the token's record is swept.

| Field | Meaning |
|---|---|
| `issuer` | The account that created the token, whose list the entry is in |
| `token` | The number of a token that account issues |

Source: `service/src/tables.rs:367`

#### AcceptedTable

A display index: the accounts that accepted a token whose issuer sees all. Write-only
database; read by the query `holders`, for that issuer.

**Key.** (`token`, `account`). **Written.** When an account accepts such a token (and for
its issuer at creation). **Removed.** When that account's own-balance row is swept.

| Field | Meaning |
|---|---|
| `token` | The number of a token whose issuer sees all |
| `account` | An account that accepted that token and so has an own-balance row of it |

Source: `service/src/tables.rs:396`

#### DayTable

A token's totals at the close of a day on which it moved. Cumulative: a day's own figures
are the difference between two consecutive days' rows. Public.

**Written by.** `transfer`, `mint`, `burn`, `baseTransfer`: the first counted or
supply-changing movement of a later day writes the row of the day that closed, once, and
its transaction pays for it. Each close also removes up to two of the token's rows older
than 18 months (the log's window). `sweep` of the token's record removes every row of the
token.
**Read by.** The query `tokenDays`.

| Member | Meaning |
|---|---|
| `token` | The token's number (key) |
| `day` | The day these are the totals at the close of, in days since 1970 (key) |
| `transfers` | Cumulative count of movements that changed the beneficiary |
| `volume` | Their summed amount (128 bits) |
| `moves` | Cumulative count of custody moves |
| `moved` | Their summed amount (128 bits) |
| `holders` | Accounts with an own balance above zero, as the record had it when the next day's first counted movement arrived (a movement that counts in no total can change it after the close) |
| `issued`, `retired` | The token's supply totals at that close |

Source: `service/src/tables.rs` (`DayRow`), `service/src/chain.rs` (`close_day`,
`remove_days`), `core/src/actions.rs` (`count`), `core/src/stats.rs` (`DayTotals`)

#### The history log

Every movement of funds and every change to a token is one **entry**, kept under its
**number** (`Seq`). The rule is in `core/src/log.rs`, over a store, so that the model and
the service run the same code; the rows are written by `service/src/history.rs`, the only
code that names the log's five tables.

**The number.** One value of the chain's sequence (`psibase::get_sequence`): `(the block's
time in seconds << 32) | (root << 24) | count`, where `count` is how many numbers were
given in the block before it, by any service. It is unique for the life of the chain, a
later entry has a larger one, and its high half is the entry's time. Never 0. A transaction
that is not included gives its numbers back.

**An entry** is one of three (`core/src/log.rs`, `Entry`):

| Entry | Members | Written by |
|---|---|---|
| Transfer | token, from, to (where the funds are after it: the temporary escrow, where the transfer waits), amount, flags, by, memo, data | `transfer`, `mint`, `burn`, `baseTransfer`; and `issuerEvent`, with flags 128 (no row changed) |
| Change | token, what, value, by (the issuer) | `create*` (created: `max_issued`), `setTokenConf` (settings: the whole byte), `setProxies` and `giveUpProxy` (proxies: `proxies | may_proxy << 8`), `cancel` (cancelled: the deadline), `setName` and `createNamed` (named: the name's code), `setIcon` (icon set), `removeIcon` (icon removed), `setHistory` (history on, history off), `sweep` of the record (removed), `describe` (described), `setHalves` (halvesSet: `a | b << 32`) |
| Swept | token, address, amount, by (the sweeper) | `sweep`, for each row removed that held funds |

Each takes a number of its own. A proxied transfer that the issuer's service did itself
makes no entry. Nothing else is logged.

**The rows.** All in the service database, under the service's own prefix with the layout
every table has (the service's number 8 bytes, the table's number 2, the index's number 1,
then the key's members big-endian):

| Table | No. | Key members | Key bytes | Value |
|---|---|---|---|---|
| `Log` | 100 | `seq` | 19 | The packed entry (`Stored`) |
| `ByAccount` | 101 | `account, seq` | 27 | Empty |
| `ByAccountToken` | 102 | `account, token, seq` | 31 | Empty |
| `ByToken` | 103 | `token, seq` | 23 | Empty |
| `PairHead` | 104 | `a, b` (a < b) | 27 | The number of the pair's newest linked transfer, 8 bytes |

The value of a `Log` row is one PSSZ variant of four fixed records (`StoredTransfer`,
`StoredChange`, `StoredSwept`, and `StoredLinked`: a transfer with its links, each the
number of one pair of the transfer's accounts and the number of that pair's transfer
before it, 9 bytes); a new shape is a new alternative. A transfer with no link is stored
as `StoredTransfer`, exactly as it was before links existed. The memo is bounded at
80 bytes and the data at 256. Sizes are in [What a row costs](#28-what-a-row-costs-in-bytes).

**Who has an entry in its list** (`log::accounts`):

- a transfer: every distinct account among the trustees and beneficiaries of its two
  addresses (1 to 4). A mint's and a burn's token-side address is `{issuer, issuer}`, so
  the issuer is a party. `by` is not listed for itself: an issuer taking by its right is no
  party;
- a change: `by`, the issuer;
- a sweep: the accounts of the swept address.

Each such account gets one `ByAccount` and one `ByAccountToken` row. A `ByToken` row is
written only where the token lets its issuer see all AND keeps a history at that moment
(settings 16 and 8).

**Retention.** An entry is kept 18 months: 548 days of seconds
(`LOG_RETENTION_SECONDS`), counted from the entry's own number (its block's time) to the
number of the entry being written. An entry that old is expired. Each new entry removes up
to two expired ones, oldest first (`PRUNE_PER_ENTRY`), with one bounded scan from the start
of the log; `cleanLog(n)` removes up to `n`, at most 64 (`MAX_CLEAN`). Removing an entry
removes its index rows too; the `ByToken` row is removed blind, since whether the entry was
listed for the issuer is not stored.

**A waiting transfer older than the window** keeps its address row and its funds, and is
taken or sent back as ever. Its log entry, and with it the sender's memo and data, is
gone: `AddressRow.transfer` is then null.

**Who pays.** The rows are in the main state. They are billed to the transaction that
writes them and credited to the transaction that removes them. The place that decides it
is one constant, `INDEX_DB` in `service/src/history.rs`: with the write-only database in
its place the three key-only indexes would be unbilled, leaving only the `Log` row billed.

**Read by.** The query service, through `history::Reader`: `transfer`, `transfers`,
`history`, `tokenHistory`, `AddressRow.transfer`, `Transfer.waited`, and the actions
`transfersOf` and `transfersIn`. No action of the token service reads an entry back.

**Phase 1 and phase 2** (gofractally/psibase#2582). This is phase 1: the log and its
indexes are in the main state and are written by the transfer. In phase 2 the same rows
are written by an index service; `record`, `clean` and `close_day` become messages and
nothing else changes. The numbers are taken by the transfer either way.

Source: `core/src/log.rs`, `service/src/history.rs`, `core/src/actions.rs` (`change`,
`listed`), `service/src/chain.rs` (`sequence`, `log`, `clean_log`); tests
`core/src/log_tests.rs`, `service/src/history_tests.rs`

### 5.2 Indexers

An **indexer** is a part of the node that takes what a service emits and keeps it in a form
that can be searched later, outside the service's own tables. Tokens feeds one: the merkle
indexer. It feeds the generic SQL indexer nothing: the service emits no history event, and
there are no `history.tokens.*` tables. History is the service's own
[log](#the-history-log).

#### The merkle indexer (merkle events)

The merkle indexer keeps **merkle events**: records placed in a tree whose root is in the
block's header (`BlockHeader::eventMerkleRoot`), so that a record can be proven to someone
who trusts only the chain's headers.

**How Tokens feeds it.** Tokens calls `merkle.emit(thread: 0, key, value, days: 30)`. The
`merkle` service makes the leaf (emitter = `tokens`, key, value), appends its hash to the
block's tree, and keeps the event under (emitter, key, block number, place) with its
expiry, the block's time plus `days`. (The merkle service's own comment says that dropping
expired events "does not run yet": `packages/user/Merkle/service/src/lib.rs:386`.) Tokens passes its
own key rather than the event's
name, so that transfers are not all listed under one key.

**Public.** `merkle+1` gives the value and the proof of any event to anyone who names the
emitter and the key, with no session (`packages/user/Merkle/INTERFACE.md`).

##### proven (merkle event)

The record of one transfer, provable to another chain.

**Emitted by.** `transfer`, `burn`, `baseTransfer`, when any of the bits below is set.
(`mint` never emits it: it passes flags 0 and the unissued address has no orders. The
issuer's `transfer` out of unissued with `PROVE` does.)

| Bit | Where |
|---|---|
| `PROVE` (1) | The transfer's own `flags` |
| `TRUSTEE_PROVES` (1) | The `orders` of the row the funds leave |
| `BENEFICIARY_PROVES` (2) | The `orders` of the row the funds leave |

Never emitted for an `issuerEvent`.

**Key.** 20 bytes: the token (4 bytes), the beneficiary of the address the funds left (8),
the beneficiary of the address they are at now (8), little-endian (`proof_key`). The two
people of a transfer, and a relayer told of it, can compute it. All proven transfers
between the same two beneficiaries in one token are separate events under one key, each
found by its block and place.

**Value.** The packed record:

| Member | Meaning |
|---|---|
| `token_id` | The number of the token that moved |
| `a`, `b` | Trustee and beneficiary of the address the funds left |
| `c`, `d` | Trustee and beneficiary of the address the funds are at now |
| `from_kind`, `to_kind` | The address type of the address the funds left, and of where they are now (0 to 255; 1: a waiting transfer; 3 as `to_kind`: a burn) |
| `from_tag`, `to_tag` | The tag of each of the two addresses, a `Tag`: 8 bytes each, unsigned, 0 for none (this record is read as bytes, by other chains, and never through SQL) |
| `amount` | How much moved, in the smallest unit |
| `memo`, `data` | As sent |

The transfer's flags and `by` are not in it.

**Kept.** 30 days (`PROOF_DAYS`), the longest the merkle service keeps a proof.

**What can be proven with it.** That the service `tokens` on this chain recorded, in a given
block, a movement of `amount` of the token from the one address to the other, with that
memo and data. It does not prove a balance, and it does not prove that the funds cannot be
taken back later (see Receipts). How a receipt is built and checked is the merkle service's
(`packages/user/Merkle/RECEIPT-FORMAT.md`); read `proof`, `proofAt` and `events` on
`merkle+1`.

Source: `service/src/lib.rs:1544`, `service/src/chain.rs:496`, `service/src/lib.rs:268`,
`core/src/actions.rs:1200`, `packages/user/Merkle/service/src/lib.rs:399`; tests
`core/src/rules.rs:2269`, `service/src/tests.rs:3041`

### 5.3 Dependencies

Every call Tokens makes to something outside itself, and why.

#### Dependencies of the service (on chain)

| Called | Why | Where |
|---|---|---|
| `accounts.exists` | Funds are not sent to, and nothing is recorded for, a name that is nobody's | `service/src/chain.rs:352` |
| Native `getSequence` (`psibase::get_sequence`) | One number of the chain's sequence for each log entry: a transfer's number (and a waiting transfer's tag), and the block's time in its high half for `cancel`, `sweep`, `cleanLog` and the day of the totals. Not a call to a service and not a read of a row | `service/src/chain.rs` (`sequence`) |
| `merkle.emit` | Emit the merkle event of a proven transfer | `service/src/chain.rs:528` |
| The issuer's account: `onTransfer`, `onAccept`, `onSetOrder`, `onSetOffer`, `onRead` | Ask the issuer's service about a proxied action | `service/src/chain.rs:384` |
| Native `emitEvent` | Emit a UI event with its readers | `service/src/chain.rs:493` |
| Native key-value calls (`kv_put_bytes`, `kv_remove_bytes`, `kv_scan`) | The rows of the history log, written raw | `service/src/history.rs` |

The service no longer calls `events` or `transact`, emits no history event and reads no
status row: the packages `Events` and `EventsService` are no dependencies of the package.

It trusts one account by name: its own query service `tokens+1`
(`service/src/lib.rs:249`), the only sender `readAs` takes. The service does not call `nft`,
the content store (`ipfs`), `sites` or any billing service: an icon is a handle it keeps
and never looks up, and there is no symbol service.

#### Dependencies of the query service

| Called | Why | Where |
|---|---|---|
| The tables of `tokens` (read) | Every list and record it answers | `query-service/src/lib.rs`, `query-service/src/pages.rs` |
| `tokens.readAs` | What is at one address, so that a token with proxied reads is answered by its issuer | `query-service/src/lib.rs:561` |
| The history log of `tokens` (read, `tokens::history::Reader`) | `transfer`, `transfers`, `history`, `tokenHistory`, `AddressRow.transfer`, `Transfer.waited`, `transfersOf`, `transfersIn` | `query-service/src/lib.rs`, `query-service/src/types.rs` |
| `http-server.rootHost` | The network's root host, to know which host a request came through | `query-service/src/lib.rs:1283` |
| Native database, the chain's status row | The head block's number | `query-service/src/lib.rs:317` |
| `psibase::serve_pql`, `psibase::serve_site` | Answer queries; serve the site's files | `query-service/src/lib.rs:1301`, `query-service/src/lib.rs:54` |

#### Dependencies of the client plugin

The plugin reaches everything outside itself through the host. It does not call the chain's
`accounts`, `transact` or permission services itself: the host signs in, asks the user, signs and
sends (searched for in `client-plugin/src` and `client-plugin/Cargo.toml`: no such call or
dependency). The table lists every outside call the code makes. Paths without a directory are in
`packages/user/Tokens/client-plugin/src/`.

| Called | What for | Where |
|---|---|---|
| host: `subscribe` | the wallet query, then the service's events | `state.rs:815` |
| host: `query` | a read of the query service (27 places) | `plugin.rs:85` |
| host: `read` | the same read, with its block | `plugin.rs:79` |
| host: `read_at` | a read of a given block or later | `plugin.rs:1507` |
| host: `query_as(PQL)` | a compiled query, sent whole | `state.rs:1072` |
| host: `transaction`, `submit` | one transaction, sent and awaited | `plugin.rs:283` |
| host: `submit_under` | `pay`: sent with nobody asked | `plugin.rs:4731` |
| host: `open_transaction` | a transaction other plugins add to | `plugin.rs:397` |
| host: `join_callers_transaction`, `add_allowed` | add an action to a caller's transaction | `plugin.rs:5122` |
| host: `present` | bring the wallet's view forward | `plugin.rs:682` |
| host: `dismiss`, `dismiss_to` | decided; where the user goes back | `plugin.rs:840` |
| host: `user` | who is signed in | `plugin.rs:246` |
| host: `origin`, `service` | whose view started the request | `plugin.rs:257` |
| host: `sender` | who sent the request | `plugin.rs:434` |
| host: `sleep` | one wait, to notice a silence | `state.rs:457` |
| host: tables (`Table`, `Batch`) | the plugin's rows | `lib.rs:53` |
| host: views (`Notify::views`) | sending the events of `tokens.events` | `state.rs:366` |
| host: `now_ms`, `log`, `spawn` | the clock, the log, a task | `state.rs:1108` |
| WASI: `random_get` | 16 random bytes for a request's id | `plugin.rs:592` |
| crate `client_picture` | a compiled query from memory | `lib.rs:57` |
| Files app's plugin (`ipfs.apps`): `app_usage`, `app_request`, `app_write` | `set_icon`: whether the wallet may keep files for the user, asking for room (1 MiB) the first time, and storing the image as `apps/tokens/icons/<token>` | `plugin.rs:4179` |
| profiles plugin: `profile` | `profile_of` | `plugin.rs:2780` |
| tokens service actions | see the next table | |

The actions of the `tokens` service that the plugin packs (through `tokens::Wrapper`, the
service's own declaration) and hands to the host:

| Service action | Sent by (function in `plugin.rs`) | Lines |
|---|---|---|
| `accept` | `settle`, `accept_token`, `accept_into` | 1334, 3581, 5138 |
| `transfer` | 16 functions, listed below the table | |
| `setOffer` | `create_sub_account`, `set_offer` | 3233, 3386 |
| `setOrder` | `set_order`, `set_up_escrow` | 3462, 3505, 3514 |
| `burn` | `burn` | 3567 |
| `setState` | `set_token_state` | 3602 |
| `createWith` | `create_with`, `create_proxied` | 3692, 3816 |
| `create` | `create_with` | 3698 |
| `createNamed` | `create_named` | 3749 |
| `setName` | `set_issuer_name` | 3790 |
| `sweep` | `sweep` | 3867 |
| `setProxies` | `set_proxies`, `set_flag` | 3889, 4136, 4140 |
| `giveUpProxy` | `give_up_proxy`, `set_flag` | 3914, 4144 |
| `cancel` | `cancel_token` | 3942 |
| `allowHolder` | `allow_holder` (through `record_holder`) | 279 |
| `denyHolder` | `deny_holder` (through `record_holder`) | 283 |
| `forgetHolder` | `forget_holder` (through `record_holder`) | 287 |
| `mint` | `mint` | 3979 |
| `freeze` | `freeze` | 4061 |
| `setTokenConf` | `set_flag` | 4126 |
| `setIcon` | `set_icon` | 4192 |
| `removeIcon` | `remove_icon` | 4206 |

`transfer` is sent by: `settle` (line 1336), `move_between` (line 1911), `send` (line 2812),
`accept_all` (line 2890), `withdraw` (line 2986), `deposit` (line 3050), `create_sub_account`
(line 3240), `sub_deposit` (line 3282), `sub_withdraw` (line 3307), `sub_move` (line 3342),
`transfer` (line 3419), `deposit_for` (line 3642), `take` (line 4015),
`pay` (line 4457), `request_payment` (line 4807), `refuel` (line 5058).

Notes.

- The queries' text and the reading of their answers are in
  `packages/user/Tokens/plugin/src/logic.rs`, which the client plugin includes by path
  (`packages/user/Tokens/client-plugin/src/lib.rs:19`). The rules of a standing permission are
  `packages/user/Tokens/plugin/src/standing.rs`, included the same way. The fold of events into a
  view is `tokens-core` (`packages/user/Tokens/core`).
- `host::query` is answered by "the plugin's own service" (the runtime's words for the failure
  kind `refused`, `rust/psibase_client_plugin/src/lib.rs:127`). How the host routes it to the
  query service was not read.
- The billing service is never called, and the plugin names no account for it: which account
  bills is asked of the token service's query side (`billingService`, which asks `transact`).
  The plugin uses that account and the fuel kind to word one escrow, and builds `refuel`'s
  address from the caller it has checked against it
  (`packages/user/Tokens/plugin/src/logic.rs`, `WhoBills`).
- Two more crates are linked for their interfaces only: `ipfs-client-api` (the Files app) and
  `profiles-client-api` (`packages/user/Tokens/client-plugin/Cargo.toml:27`).


## 6. Errors

Every refusal of the service, by its exact words. A refusal aborts the transaction; nothing
the action did is kept. The words are fixed text in `core/src/lib.rs:341`.

| Words | Means | Said by |
|---|---|---|
| "token not found" | No token has this number (never created, or cancelled and swept) | Every action that names a token |
| "only the token's owner may do this" | The sender is not the token's issuer | Issuer-only actions; a mint by another account |
| "amount must be more than zero" | The amount (or `max_issued`) is 0 | `transfer`, `mint`, `burn`, `issuerEvent`, `create*` |
| "insufficient balance" | The address has no row, or holds less than the amount | `transfer`, `burn`, `baseTransfer` |
| "max issued supply exceeded" | A mint of more than `max_issued` less `issued` | `mint`, `transfer` from unissued |
| "amount too large" | The amount at the destination, or `retired`, would pass 2^64 - 1 | `transfer` |
| "from and to are the same" | The two addresses are one | `transfer` |
| "account does not exist" | A receiver, a beneficiary or a recorded account is no account | `transfer`, `setOrder`, `allowHolder`, `denyHolder` |
| "token is unfreezable" | Freezing, after the issuer gave that up | `freeze` |
| "this address is frozen" | The address funds leave or arrive at is frozen | `transfer` |
| "no such transfer flags" | A flag bit other than 1 and 2 | `transfer` |
| "the address's terms are not the terms the depositor expects" | `terms` was stated and the escrow's terms differ | `transfer` |
| "the account has not accepted this token" | An own balance that would receive, or a trustee that would open a row, has no balance row | `transfer`, `setState`, `setOffer`, `setOrder`, `freeze` |
| "the issuer has rejected this account" | The issuer recorded a rejection in advance | `accept` |
| "the issuer has not approved this account" | Not said on chain: the tests' model of an issuer that refuses | (model only) |
| "the token is open to all" | Recording an approval or rejection for a token without accept in `may_proxy` | `allowHolder`, `denyHolder` |
| "this token is cancelled" | The issuance was cancelled | Every action but the reads and `sweep` |
| "this token is not cancelled" | Sweeping a live token | `sweep` |
| "token is uncancellable" | Cancelling, after the issuer gave that up | `cancel` |
| "at most 30 days" | `days` above 30 | `cancel` |
| "only the issuer sweeps before the deadline" | A sweep by another account before the deadline | `sweep` |
| "too many rows in one sweep" | More than 32 items | `sweep` |
| "funds of this token are left" | Removing the record while `issued` differs from `retired` | `sweep` |
| "this action of the token is not proxied" | A base action or `issuerEvent` while the group's bit is clear in `proxies` | `base*`, `issuerEvent` |
| "the token may not proxy this" | A proxy bit above 8, or outside `may_proxy` | `createWith`, `setProxies`, `giveUpProxy` |
| "a proxied token keeps take, freeze, cancel and issuer-sees-all" | `may_proxy` not 0 with settings 1, 2 or 4, or without 16 | `createWith`, `createNamed` |
| "give up every proxy right first" | Giving up a right while `may_proxy` is not 0 | `setTokenConf` |
| "the issuer's service refused" | Not said on chain: the tests' model. On chain the issuer's service aborts with its own words | (model only) |
| "this setting is fixed when the token is created" | `setTokenConf` with bit 16 (the issuer sees all), alone or with others | `setTokenConf` |
| "precision too large" | Precision above 8 | `create*` |
| "no such setting" | A settings bit that does not exist (any but 1, 2, 4, 8, 16); or `setTokenConf` with 0 | `createWith`, `createNamed`, `setTokenConf` |
| "this setting is turned on and off with setHistory" | `setTokenConf` with bit 8 (the issuer keeps a history), alone or with others | `setTokenConf` |
| "only a token created to let its issuer see all keeps a history for its issuer" | Bit 8 without bit 16 at creation; or `setHistory` on a token without bit 16 | `createWith`, `createNamed`, `setHistory` |
| "an escrow opened empty needs the term that keeps it at zero (32)" | `setOrder` with `on` false and terms that lack 32, by the trustee, where the address has no row | `setOrder` |
| "memo longer than 80 bytes" | The memo is too long | `transfer`, `mint`, `burn`, `issuerEvent` |
| "memo is not text" | Not said by any code path read (see Open questions) | (none found) |
| "data longer than 256 bytes" | `data` is too long | `transfer`, `issuerEvent` |
| "data is not valid pjson" | `data` is not empty and not well-formed pjson | `transfer`, `issuerEvent` |
| "not a content id" | The 36 bytes of the handle are not a content id's (version 1, codec 0x55 or 0x70, 0x12, 0x20, then the hash) | `setIcon`, `setMark` |
| "token has no icon" | Nothing to remove | `removeIcon` |
| "display name longer than 32 bytes" | The display name is too long | `describe` |
| "description longer than 60 characters" | The description has more than 60 characters | `describe` |
| "rim longer than 16 bytes" | The rim's words are too long | `describe` |
| "not one line of text" | A text holds a control character (U+0000 to U+001F, U+007F to U+009F) or a line or paragraph separator (U+2028, U+2029) | `describe`, `nameKind` |
| "the account has no mark" | Nothing to remove | `removeMark` |
| "the mark's file is not in the file store: store it first" | The content store has no file under the handle | `setMark` |
| "a mark's file is at most 32,768 bytes" | The stored file is larger than a mark may be | `setMark` |
| "a trustee names its kinds of account from 16 up" | The kind is one of the token rule's own (0 to 15) | `nameKind` |
| "kind name longer than 24 bytes" | The name is too long | `nameKind` |
| "the halves are two other tokens that exist" | A half is no token, is the token itself, or is the other half (or one half alone is 0) | `setHalves` |
| "not authorized" | The sender is no party of the address (and has no issuer's right); or may not read it; or is not the service allowed (`readAs`) | `transfer`, `setOrder`, `getBalance`, `getEscrow`, `readAs` |
| "no token numbers left" | The counter of token numbers is used up | `create*` |
| "not an address" | The address is not well formed, or names unissued or retired where it may not | Every action that takes an address |
| "this kind of address cannot be named here" | `to` of kind 1 or 2; an offer of kind 1 to 15; opening a kind-1 row | `transfer`, `setOffer`, `setOrder` |
| "the sender may not take from this address" | The sender's withdraw bit is not in the row's terms; or `from` is retired | `transfer` |
| "these funds leave only in full" | A part of an all-or-nothing row | `transfer` |
| "the receiver rejects this token" | The receiver's arrival setting is reject | `transfer` |
| "no such escrow, and the trustee does not offer one" | Opening a row as anyone but its trustee, with no offer; freezing an escrow with no row | `transfer`, `setOrder`, `freeze` |
| "the trustee has not opened this escrow to deposits" | A stranger pays into an escrow without "others may deposit" | `transfer` |
| "an escrow cannot acknowledge a transfer" | The wait flag with `to` an escrow or retired | `transfer` |
| "no such escrow terms" | Terms that cannot be offered, or are not the row's or the offer's | `setOffer`, `setOrder`, `transfer` |
| "no such state" | `state` above 2 | `setState` |
| "not a token name" | The name's number is 0, or is not the exact code of a text (it does not encode back to itself) | `setName`, `createNamed` |
| "the issuer has used this name before" | The issuer has given this name to another of its tokens, which it may since have cancelled and swept: a name is never given again | `setName`, `createNamed` |
| "the token is named already" | A second `setName` | `setName` |

Words that come from elsewhere: a proxied action refused by the issuer's service carries
that service's own words; an action whose arguments cannot be unpacked (a memo over 80
bytes, a precision over 8, as their types declare) may be refused before the service's own
check with words of the platform (so does a `TokenName` written in JSON as a text that is
no name); `merkle.emit` and `accounts` have their own.

Refusals of the query service and of the client plugin are listed in their entries. Those
the query service gained with the history log:

| Words | Means | Said by |
|---|---|---|
| "permission denied: a transfer is read by the accounts of its two addresses, and by the issuer of a token created to let its issuer see all" | The asker is no party of the transfer of that number | `transfer`, `transfers` |
| "this token keeps no history for its issuer: its issuer turns that on with setHistory" | The token's setting 8 is off | `tokenHistory` |
| "permission denied: a party's transfers are read by the party and its own sub-accounts" | The caller is not `party` or one of its sub-accounts | `transfersOf`, `transfersIn` |
| "at most 100 transfers per query" | More than 100 numbers | `transfers`, `transfersOf` |

Source: `core/src/lib.rs:341`; test `core/src/lib.rs:416`

## 7. Open questions

What the code and the notes did not settle, where a name suggests one thing and the code
does another, and where two readings are possible. Nothing here is guessed in the chapters
above; where a chapter says "not established", the point is listed here.

### 7.1 The service

1. **Where a precision above 8 and a memo over 80 bytes are refused, and with which
   words.** The rules say "precision too large" and "memo longer than 80 bytes"
   (`core/src/actions.rs:711`, `core/src/actions.rs:470`). The argument types `Precision`
   and `Memo` also declare the bound (`rust/psibase/src/services/token_types/precision.rs:24`,
   `rust/psibase/src/memo.rs:31`), and whether an action's arguments are unpacked by a
   checking reader, which would refuse first with the platform's words, was not established.
2. **The sizes of the log's rows are computed, not yet read from a run here.** The values
   in [What a row costs](#28-what-a-row-costs-in-bytes) (76, 22 and 46 bytes of value; 211
   bytes and 316 billed for a plain transfer) follow from the declared types and the
   storage curve. A chain test asserts them
   (`service/src/history_tests.rs`); this document does not quote a measured run.
3. **Who is credited for an expired log entry.** The bytes go to the transaction that
   removes the entry (the next transfer's, or `cleanLog`'s caller's), not to whoever paid
   for it. That is how a row in the main state is billed; whether the original payer
   should be credited instead is not decided.
4. **Three refusals are never said on chain.** "the issuer has not approved this account",
   "the issuer's service refused" and "memo is not text" are declared
   (`core/src/lib.rs:341`) and used only by the tests' model of an issuer
   (`core/src/model.rs:529`), or not at all. On chain an issuer's refusal carries the
   issuer's own words.
5. **`getEscrow` and the type `Escrow` describe any address**, an own balance and the
   unissued and retired addresses included (`service/src/lib.rs:1341`). The name suggests
   escrows only.
6. **A token's settings have three names.** The record's member is `flags`
   (`TokenRow.flags`), `createWith` and `createNamed` call the argument `settings`, and
   `setTokenConf` calls it `setting`. The type is one, `TokenSettings`, and the values are
   the same bit values in all three (`service/src/lib.rs:435`, `service/src/lib.rs:1213`).
   A transfer's `flags` is another byte with another type (`TransferFlags`).
7. **"only the token's owner may do this"** is said where every note and comment says
   "issuer" (`core/src/lib.rs:330`).
8. **"too many rows in one sweep"** counts every item named (rows, offers, holder records,
   the record), not rows alone (`core/src/actions.rs:1883`).
9. **"no such escrow, and the trustee does not offer one"** is also what `freeze` says of
   an escrow that has no row, where no offer is in question (`core/src/actions.rs:1533`).
10. **A token's name is validated on chain** (it was not): `setName` and `createNamed`
    refuse 0 and every number that is not the exact code of a text. Kept here because
    earlier notes list it as open.
11. **The design note says the transfer's UI event carries the terms and the orders of both
    rows** (`ONE-TRANSFER-DESIGN.md`, section (d)); the event carries the two terms only
    (`core/src/events.rs:66`). Orders changes are told by `OrdersSet`.
12. **`canReceive` answers for one sender only**: the trustee of `from`, with flags 0 and
    terms 0 (`core/src/actions.rs:914`). For a transfer sent by the beneficiary of `from`
    or by the issuer, or one that states terms, the arrival may differ; no action answers
    those cases beforehand.
13. **`getEscrow` and the query `address` do not answer the same askers.** The action
    answers a sub-account of the trustee (`core/src/actions.rs:1795`); the query field was
    reported not to (see 7.2).
14. **The refund for sweeping.** What becomes of the storage a sweep frees (who is credited,
    and what share) is the billing service's rule, outside this package, and was not
    established here. The design note describes it (`ONE-TRANSFER-DESIGN.md`, "Cancelling an
    issuance").
15. **The order of a block's events at a reader** is stated in `README.md` ("The live
    view") and held by a test of the view (`core/src/tests.rs:1101`); the node's side of it
    is outside this package.
16. **Where an icon's file lives, and what removing it does.** The service keeps a handle
    and never asks the content store about it (`core/src/actions.rs:1628`). The wallet
    stores the image in the issuer's own files (`apps/tokens/icons/<token>`), so the issuer
    can delete it, and nothing tells the token service: the token then keeps a handle
    whose file is gone, and a page shows no icon. Whether the file should be kept by
    somebody other than the issuer (pinned by the service, or by the network) is not
    decided. `removeIcon` does not delete the file either.
17. **Decisions the notes mark "to confirm"** and that the code implements one way today
    are listed, with the alternative of each, in `DECISIONS-FOR-REVIEW.md`. The ones a
    builder is most likely to meet: whether a transfer into another trustee's escrow must
    state `terms` (today it may leave them at 0); that a recorded rejection stops binding
    once the issuer gives up its say over holders; that a base action works only while its
    group is proxied now; that the claim of a waiting transfer is not counted as a custody
    move (`core/src/stats.rs:82`).
18. **Designed, not built**: a withdraw delay on an address, and draw permissions
    (`ONE-TRANSFER-DESIGN.md`, "Withdraw delay"; `DECISIONS-RECORD.md`, entries 38 and 39).
19. **The design note says the sender of a waiting transfer orders its acceptance proven
    "in one transaction"** (`ONE-TRANSFER-DESIGN.md`, section (c)). The escrow's tag is the
    transfer's number, which the chain gives when the transfer runs, so a signed
    transaction cannot name it beforehand. A service that sends the transfer has the
    number as the action's return value and can name the address in the same transaction;
    a person's wallet uses a later transaction.
20. **The rule "a trustee has accepted the token" is not checked for the temporary escrow of
    a transfer that waits** (`core/src/actions.rs:851`), while the design note states it for
    every trustee (`ONE-TRANSFER-DESIGN.md`, "Accepting a token", B).
21. **`Quantity` is not declared final.** `Address`, `OfferKey`, `IssuerName`, `TokenName`
    and `ContentId` are `definition_will_not_change`; `Quantity`, which every amount of an
    action is, is not (`rust/psibase/src/services/token_types/quantity.rs:35`). Whether it
    is to be fixed the same way is not decided.
22. **The UI events are packed by hand.** `core/src/events.rs` writes and reads each
    event's bytes itself; the events have no declared schema and no declared bound. A
    declared form (a `tokens-events` crate under `#[psibase::ui_events]`) is designed and
    not built in this step (see Planned changes).
23. **`transfersOf` and `transfersIn` inside a transaction.** The source's comment says
    they may be called "while a query is served or in a transaction" (they read rows of
    the main state). No test calls them from a transaction.
24. **`transfersIn` with a counterparty reads only linked rows' transfers.** The chain of
    a pair holds the transfers that touched a row whose terms have bit 8 and whose trustee
    is one of the pair. There is no account-wide switch: an account's own balance is never
    linked, and a row opened without the bit never becomes linked. A pair with no chain is
    answered an empty page, which does not say that the two never transferred.
25. **`history` has no filter.** One address's movements (a row's Details) are kept by the
    view from the pages it reads, and so is the history without fuel use that the older
    plugin's `history` answers; such a page can show fewer rows than were read. The
    wallet's own Activity leaves nothing out. Nothing is added per transfer for them.

### 7.2 The query service

- The values of the pql door's limits on one query. The source says
  `psio::graphql::Limits::default()` "(query size, depth, response size)"
  (`rust/psibase/src/serve_http.rs:289`, `:308`). The `psio` sources are not in this
  worktree (`external/psio` is absent). A `psio` checkout in another tree has 8 MiB of
  response and 8192 field and argument units, with no cost limit; whether that is the
  version this tree builds against was not checked.
- Whether a refusal by a service that a field called fails that one field or the whole
  request. For `address` of a token whose reads its issuer answers, the test accepts
  both (`packages/user/Tokens/service/src/issuer_tests.rs:652` to `:664`).
- That all fields of one query are read at one block. The source says so in comments
  (`packages/user/Tokens/query-service/src/lib.rs:312`, the comment on `mine` at
  `lib.rs:376`, `packages/user/Tokens/README.md:162`). No test that I read compares two
  fields of one answer for this.
- The letter case of hex in `Transfer.data`. Tests compare `data` after making it lower
  case (`tests.rs:3334`, `issuer_tests.rs:1976`). (A tag is a number now and has no case.)
- **`headBlock` is kept for now.** History is a table of the service and is complete as of
  the block every other field is read at, so no page needs it to wait for history. The
  wallet's snapshot queries still ask for it; it goes when they no longer do.
- **The text forms of `Amount`, `Volume`, `Tag` and `Seq` through the node's text door** (query
  text posted to `/graphql`, answered as JSON) are made by the node's converter from the
  pql answer. They are right only where the converter knows each scalar's text form (a
  64-bit number above 2^53 in quotes, a 128-bit `Volume` as digits). The chain tests read
  through psio's client; what a node built without those forms answers was not tested here.
- How a client outside the tests attaches the session to a request. The tests use the
  test chain's `login` and `graphql_auth` (`rust/psibase/src/tester.rs:1229`, `:1239`);
  the browser path (the supervisor, the plugin's `authorized::graphql` named in the
  refusal at `lib.rs:357`) was not read.
- How a page shows an icon. The content store answers a file by id as
  `application/octet-stream` (`rust/psibase/src/services/token_types/content_id.rs:13`); the
  image's type is not kept by the token service. How the wallet's page turns those bytes
  into a picture was not read (`packages/user/Tokens/ui`), and no test of this package
  loads an icon from the store's door.
- `tokenByName` with a `name` that is no name's text. The source's comment says the query
  is refused (`packages/user/Tokens/query-service/src/lib.rs:664`), because the text is not
  a `TokenName`; the test reads only names that are well formed
  (`packages/user/Tokens/service/src/tests.rs:4083`). Whether the refusal fails the one
  field or the whole request was not tested.
- `tokenStats.day` for a token that has not moved: `0` by the source
  (`packages/user/Tokens/core/src/stats.rs:33`); the member's older comment said "the day
  these are the totals of", which fits `tokenDays` only.
- `holder` for a token that does not exist, asked by a third account: refused by the
  code as written (nobody is the issuer of a missing token, `lib.rs:781`); not shown by
  a test.
- The rule "a transfer that waits is counted once, when it is sent" is marked as
  proposed, not decided, in the source (`packages/user/Tokens/core/src/stats.rs:75`). It
  is what the code does now.

### 7.3 The client plugin

- Fifteen methods that the earlier reference listed as checking no caller (`summary`,
  `balances`, `waiting`, `held_for_me`, `history`, `requests`, the link and amount helpers
  and others) have a class in the caller table now, and all but `token`, `token_stats`,
  `find_token`, `to_units` and `to_decimal` are `OwnView`. Each entry's "Caller" line gives
  the class and its line in `callers.rs`; what the entry says beyond the class (signed in,
  the read grant, which app) was written from the method's code before the table existed and
  was not checked again for the methods this step did not touch.
- The exact events of the blocks in which a waiting payment arrives and is accepted. The test of
  the first payment (`packages/user/Tokens/client-plugin/tests/wallet.rs:1101`) asserts the
  actions and not the events; the order given is read from
  `packages/user/Tokens/client-plugin/src/state.rs:742`.
- For commands other than `send`, `accept`, `decline`, `cancel` and `accept_all`, the entries
  above say which events "then" follow from the block. Those lists are read from how
  `packages/user/Tokens/client-plugin/src/state.rs:742` compares the tables, and from the
  service's summary of who is sent which event; no test that was read asserts them for each
  command (for example for `allow_holder`, `set_offer`, `freeze`, `set_order`, `sweep`). Where an
  entry says "the block's events" and no more, the events were not established.
- `holder`: the api's earlier comment said "Public". The query names no reader
  (`packages/user/Tokens/plugin/src/logic.rs:754`), and the method itself is for the own view only
  (`packages/user/Tokens/client-plugin/src/plugin.rs:2328`). Whether the service answers that
  query for anybody was not read in the service.
- `request_read` and `request_permission` refuse a caller that is not the app the user is in with
  the words of a payment: `A payment is taken by the app the user is in, from the account its page
  showed` (`packages/user/Tokens/client-plugin/src/plugin.rs:4501`,
  `packages/user/Tokens/plugin/src/errors.rs:43`). The words do not fit a read; the code uses
  them.
- `summary().reason`: the api's earlier comment said "why it is stale". The code also sets it for
  `answered` and `failed` (`packages/user/Tokens/client-plugin/src/state.rs:973`).
- `Requested::expires` for a request without a recorded time: the code answers 0
  (`packages/user/Tokens/client-plugin/src/plugin.rs:946`). Which requests can lack one today was
  not established; the code's comment speaks of rows written by an earlier version.
- **The wallet has no form to name an unnamed token.** The method `set_issuer_name` exists
  (`packages/user/Tokens/client-plugin/api/src/lib.rs:2469`), and no kind of `Draft` runs it
  (`draft::CREATE` names a token only when it is created,
  `packages/user/Tokens/client-plugin/api/src/lib.rs:1329`). A view that wants to offer it
  calls the method itself.
- **The client API keeps plain bytes** where the service's interface has named types:
  `TokenInfo.proxies` and `may_proxy`, the `kind` of an `Address`, terms and orders are `u8`
  in `tokens-client-api` (the crate depends on psio only, not on the SDK), with the
  constants of its own modules (`proxy`, `flag`). `TokenInfo.icon` is likewise plain bytes
  (36, or none), not a `ContentId`, and `TokenInfo.name` is text, not a `TokenName`.
- `set_icon` is two transactions (the Files app's write, then `setIcon`): the Files app's
  plugin cannot add its write to another plugin's transaction. If the second is not applied,
  the plugin puts the user's files back as they were and the token keeps its old icon
  (`setting_an_icon_stops_where_the_files_app_or_the_chain_refuses_and_says_which`).
- `set_proxies` and `give_up_proxy` pass their bits to the service unchecked
  (`packages/user/Tokens/client-plugin/src/plugin.rs:4001`,
  `packages/user/Tokens/client-plugin/src/plugin.rs:4026`); what the service refuses was not read.
- `sweep` takes no offers (the plugin sends an empty list,
  `packages/user/Tokens/client-plugin/src/plugin.rs:3957`); the plugin's README says offers are
  swept "through the service's own action". No method of this interface does that.
- `link`: the README of the token package names the routes and their parts; the body follows the
  code (`packages/user/Tokens/client-plugin/src/show.rs:1523`). The route
  `/token/<id>/<trustee>/<type>[/<tag>]` is read as its token's page; the code's comment says the
  page has no screen for an account's own route yet.
- `page` for the reads of the device's tables (`permissions`, `payment_permissions`, `decisions`,
  `readers`, `requests`): what the table's `range` does with a page that has no size was not read
  (it is the runtime's, `rust/psibase_client_plugin/src/table.rs`).
- `card`: the name of the landing page's app (`www`) is the runtime's constant
  (`rust/psibase_client_plugin/src/card.rs:38`); nothing in the wallet names it.
- The caller table (`packages/user/Tokens/client-plugin/src/callers.rs`) has 105 methods.
- Group (b) is headed "methods the views call today" as asked. Which of them the web page calls
  today was not established: the page's sources (`packages/user/Tokens/ui`) were not read. The
  terminal view (`packages/user/Tokens/cli-view`) was read only for how it calls and handles
  events.
- The picture's schema (group a): the statement that it mirrors the query service's schema rests
  on the module's own description and on its statement that a chain test proves it
  (`service/src/picture_tests.rs`); that test and the field definitions below line 62 of
  `picture.rs` were not read.
- How the host routes `host::query` and `host::read` to the query service, and what
  `client_picture::host_message` takes, were not read.


### 7.4 The client plugin's types

Each item is a meaning that could not be fixed from the code and tests that were read, a
name that suggests one thing while the code does another, or a place with two readings.
"The API comment" is the comment in the API file as it stood when this was written; that
file was being edited at the time, so the line numbers are those last seen.

- `TokenStats` (all members), `packages/user/Tokens/client-plugin/api/src/lib.rs:150`. The plugin
  passes on the query service's `tokenStats` answer
  (`packages/user/Tokens/plugin/src/logic.rs:550`). What counts is decided in the service
  (`packages/user/Tokens/core/src/stats.rs:61`): see "Token statistics" in the concepts and the
  query type `TokenStats`. The totals are of all time.
- `Summary.balances`, `packages/user/Tokens/client-plugin/api/src/lib.rs:56`. The name suggests a
  count of balances. It counts lines, and a line exists for a token of which something only waits
  for the user (`packages/user/Tokens/client-plugin/src/state.rs:1158`).
- `Linked.back` and `Requested.back` / `Back.back`. The same member name holds two things:
  in `Linked` a whole `https` address
  (`packages/user/Tokens/client-plugin/src/show.rs:1447`); in `Requested` and `Back` a path
  that begins with `/` (`packages/user/Tokens/client-plugin/src/plugin.rs:878`).
- `ActivityRow.effect` and `Activity.effect`. The same member name holds two sets of words:
  "in", "out", "none" in the row; "incoming", "outgoing", "neither" in the movement
  (`packages/user/Tokens/client-plugin/src/show.rs:649`).
- `Activity.time`, `packages/user/Tokens/client-plugin/api/src/lib.rs:725`. The text is passed on
  as the node wrote it (`packages/user/Tokens/plugin/src/logic.rs:2601`). A comment in the plugin
  gives the form "2026-12-03T10:00:01.000Z"
  (`packages/user/Tokens/client-plugin/src/show.rs:686`). The node's code that writes it was not
  read.
- The form of a cursor. The API says cursors are opaque. For a table's rows the cursor is the hex
  of the row's key (`rust/psibase_client_plugin/src/page.rs:139`). A cursor that continues at the
  node is the query service's (for an address list, text such as `7/alice/16/0`, the tag in
  decimal digits); a view passes it back and does not read it.
- **The client API's `Address` is not the 25-byte twin of the service's.** The service's
  `Address` is fixed and final, 25 bytes. `tokens-client-api`'s `Address` has the two accounts
  as names in text, `kind`, `tag: u64` and a display member `name`
  (`packages/user/Tokens/client-plugin/api/src/lib.rs:465`), so it packs to other bytes and may
  still change. Comments in the SDK and in the service's test say the wallet's API holds its
  address to the same 25-byte vector (`rust/psibase/src/services/tokens.rs:1566`,
  `packages/user/Tokens/service/src/tests.rs:3912`); no such test is in the API crate.
- `Requested.expires` of 0, `packages/user/Tokens/client-plugin/api/src/lib.rs:568`. The code
  answers 0 where the row has no `decide_by`
  (`packages/user/Tokens/client-plugin/src/plugin.rs:984`). Every place that was read writes a
  `decide_by`; whether a row without one can still exist (one written by an earlier version) is
  not established.
- The generated list names no module of constants. Every table of constants in this
  fragment was written from the API file alone.


### 7.5 Planned changes

Changes that are decided or proposed and not built. Nothing in this section exists in the
code today, and nothing in the chapters above describes it. It is here so that a reader
knows which parts of the reference are expected to change. Where a row below contradicts
the reference, the reference says what the code does today and this row says what it will
do.

**Built in step 3, and no longer planned** (gofractally/psibase#2582, on the native call
`getSequence` of #2580): every transfer takes one number of the chain's sequence, returns
it, and is logged under it; a waiting transfer's tag is that number, and two identical
transfers wait as two rows; a transfer's memo is read by that number, by its parties only;
history is a log in tables of the service's own, with no SQL and no `events` service; a
cursor of history is the entry's number, typed (`Seq`), not text. The chapters above
describe these as they are.

**The history log, phase 2:**

| Change | Status |
|---|---|
| The log's rows and its indexes written by an index service (a sub-account of `tokens`, gofractally/psibase#2405) in place of the transfer itself, which moves the work to a background thread and the rows out of the main state. Today (phase 1) they are in the main state and are billed to the transfer's payer | Decided; not built |
| The UI events declared and bounded: a `tokens-events` crate under `#[psibase::ui_events]`, each event's size bounded (the largest, `Transferred`, at 425 bytes), in place of the hand packing of `core/src/events.rs` | Designed; not built in step 3 |
| `headBlock` removed from the query schema, once the wallet's snapshot queries no longer ask for it | Stated in the source's comment; not built |

**Types and storage:**

| Change | Status |
|---|---|
| A row's value no longer repeats the members of its key (an address row is 37 bytes of key and 47 of value today, of which 10 are not already in the key) | Agreed in principle; needs the SDK's table form |

