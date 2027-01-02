# A token's terms page

gofractally/psibase#2404, decision 33: "A link to genesis.network/token/symbol|num/terms
is the terms, and it can have a simple contract + accept / reject button on it... Every
issuer would follow the same convention." (His sentence is of its day: there is no symbol
now, the address names the token by its issuer's name of it or by its number, and the
network token's issuer is the account `psi`.)

## The convention

Every token's issuer serves the token's terms at one address, on the issuer's own host:

```
https://<issuer>.<network>/token/<name or number>/terms
```

- `<issuer>` is the account that created the token (a token's issuer never changes).
- The token is named by its number, or by the name its issuer gave it, exactly as it is
  written, in small letters (`/token/psi/terms` and `/token/1/terms` are one page on
  `psi`'s host; `/token/usd-savings/terms` on `mybank`'s). The issuer is the account of
  the host that is asked, so the name alone says which token. Both last: a name is given
  once and never changed. A link is written with the name where the token has one, else
  with the number (`terms::address_name`).
- A token of ANOTHER issuer asked for on this host is answered 404 "Not this issuer's
  token", naming the issuer, with a link to the same token's terms on that issuer's host.
  A name that is no token's is answered 404 "No such token".
- The network token's page is `https://psi.<network>/token/psi/terms`: the account `psi`
  issues it and has no code, so its host is served by the `terms` service (below).

### What the page shows

1. The token's name and number, and its issuer.
2. **What the issuer can do**, six sentences, each marked held or given up, from the
   token's settings on the chain as they are when the page is asked for: whether the
   issuer's contract runs any part of the token (and which groups of actions it is asked
   about now, and may come to be); take; freeze; cancel; who may hold it; whether the
   issuer sees all balances and transfers. The words are the wallet's
   (`ui/src/lib/issuer.ts`, `issuerRights`), kept in a second place, `terms/src/lib.rs`
   (`rights`).
3. **Supply**: in circulation, ever minted, destroyed, the most that can ever be minted,
   decimal places; and a line where all that can be minted has been.
4. **From the issuer**: the issuer's own text (below), as plain paragraphs. It is said
   beside it that the settings are what the network enforces and no text changes them.
5. **Your choice**: where the signed-in account stands, and the buttons.
6. Where an app sent the visitor with a return address, a link back to it.

The page is a whole document without its script: 1 to 4 are made by the node. Only 5
and 6 need the script.

### What the buttons do

The page's script calls the tokens plugin through the supervisor, as any app's page
calls another app's plugin. The page runs on the issuer's origin and is trusted with
nothing: it holds no token and no key and sets no session; the user is asked, on the
supervisor's own page, before this app may read where they stand or act for them, and
comes back to the same address to press again.

| the account | the page says | Accept | Reject |
|---|---|---|---|
| nobody signed in | (the node sends a signed-out visit through the normal sign-in, back to this address; where the node does not, the page offers Sign in) | | |
| not asked yet | "This page has not asked your wallet..." and "Show where I stand" | reads where the account stands first, then as below if the button still means what it said | the same |
| has not accepted | "<account> has not accepted <token>." | `accept(token)`: agrees to the terms; a balance is opened; not undone | **sends nothing** (see "For review", 1) and says why |
| has accepted | "<account> has accepted <token>." | (not offered) | `setState(token, reject)`: from now on nobody can send the account this token, not even a payment that would wait; it keeps what it holds |
| accepted, and refuses it | "... now refuses it: nobody can send you <token>. You keep what you hold." | `setState(token, ask)`: payments are taken again and wait to be claimed | (not offered) |
| the issuer cancelled the token | "... there is nothing to accept." | | |

Accept is `accept` alone: it pairs no `setState` with it. Payments to the account then
wait to be claimed (the default, "ask"); letting them land without asking stays a
setting of the wallet's token page.

Where the issuer chooses its holders, the page says that accepting asks the issuer; a
refusal by the issuer is the chain's own message, shown as it comes.

### The return address

An app that sends a user to a terms page may add where to come back to:

```
https://<issuer>.<network>/token/<name or number>/terms?return=<address, percent-encoded>
```

The page shows it as a link ("You were sent here from <host>. When you are done:
<address>") from the start. It is shown only if it is an `https` address of an app's
host on this network (the page's own host with its first label replaced, the same port;
no user or password in it; not one of the node's own `x-` hosts). The page never
follows it by itself and adds nothing to it: no token, no session, not what the user
chose. The app asks again when the user is back.

## What an app can ask instead of opening the page

**The token's terms**, publicly, from tokens' query service (any app, through its own
host: `POST /proxy/tokens/graphql`):

```graphql
{ token(tokenId: 1) { id precision flags proxies mayProxy cancelled issuer issued retired maxIssued name label } }
{ tokenByName(issuer: "psi", name: "psi") { id issuer } }
```

`flags` bits: 1 unrecallable, 2 unfreezable, 4 uncancellable, 16 issuer sees all;
`proxies` / `mayProxy` bits: 1 transfers, 2 who may hold it, 4 set-up, 8 balances. The
tokens plugin gives the same as a record (`queries.token`, `queries.find-token`).

**Whether the signed-in user has accepted a token.** An app may hold its own pages back
until the user has accepted a token's terms. That is enforced in the user's browser
only: the chain tells no app about another account (no public read, no attestation by
the issuer, no table of readers).

- An app with a client plugin: the tokens client plugin's `acceptance(token)` under the
  read grant (`APP-READ-GRANT.md`): `"none"`, `"accepted"` or `"rejected"`.
- An app with a legacy plugin, or a page: the tokens plugin's
  `helpers.acceptance(token-id) -> none | accepted | rejected`; the user is asked once
  per app by the permissions prompt before an app other than the wallet is told.

`rejected` is the account's own refusal (it accepted the token and refuses it now).
What the token's issuer recorded for the account is not said: an account the issuer
rejected has not accepted, and the answer is `none`.

The flow:

1. The app asks. `accepted`: go on.
2. `none` (or `rejected`): the app shows the token's terms link, with its own page as
   the return address.
3. The user reads the terms on the issuer's page, presses Accept, and follows the link
   back.
4. The app asks the plugin again. Nothing in the address says what the user did.

The answer proves nothing to anybody: it is the user's own browser speaking. What the
token service enforces (an account that has not accepted holds nothing as a trustee) it
enforces whatever an app was told.

## How an issuer adds the page

**An issuer whose account runs a service**: three lines, and the page is the same as
every other issuer's.

```toml
# Cargo.toml of the service
[package.metadata.psibase]
server = "<the service>"              # it answers its own host
data = [{ src = "site", dst = "/" }]  # its site: the issuer's own text

[dependencies]
tokens-terms = { path = "<...>/Tokens/terms", version = "0.29.0" }
```

```rust
#[action]
fn serveSys(request: HttpRequest, socket: Option<i32>, user: Option<AccountNumber>) -> Option<HttpReply> {
    tokens_terms::serve(&request)   // None for any other request: that goes to the site
}
```

A service that already serves its host calls `tokens_terms::serve(&request)` first, or
last, in its own `serveSys`. The package needs `Sites` and `Tokens` among its
dependencies.

**An issuer that is a plain account** (a token made in the wallet): one action, once,
sent by the issuer:

```
http-server.registerServer("terms")
```

`terms` is a service of the Tokens package whose whole code is the line above.
The issuer's host then answers the terms pages of its tokens, and everything else from
its site as before.

**Every issuer says that its host has a page at its own address**, once, beside the
set-up above:

```
http-server.setOwnAddress(true)
```

The terms page is framed by nobody (its content policy, below), so the dock cannot
show it, and a browser tab that opens the address of an app that has not said so is
sent into the dock. A plain account sends the action itself, with `registerServer`; an
issuer whose account runs a service has it in its package's install step
(`postinstall`), sent as the issuer.

**The issuer's own text** is a file of the issuer's site, plain text (`text/plain`),
paragraphs separated by a blank line, at most 16 KiB shown:

- `/token/terms.txt`: for every token of the issuer;
- `/token/<number>/terms.txt`: for one token, shown in its place.

Nothing in it is markup. An issuer changes it by storing the file again; no code
changes. Without one the page says the issuer has published no text.

**The reusable piece** is the library crate `terms/` (`tokens-terms`): the document,
the words, the script (`/token/terms.js`, `/token/terms-logic.js`) and the style sheet
(`/token/terms.css`), which every issuer's host serves from the same bytes, under the
content policy the library sets (Sites' default policy with what the page does not use
taken out: no script but this host's files, requests to this host only, frames only the
supervisor's and the key vault's, framed by nobody, no form).

Who serves it today: `terms` for the account `psi` (the network's token; the boot
registers it and stores the text) and for any other account that names it, the example issuers `fee-issuer`, `bk-issuer` and
`ti-approve` (package TestIssuers). The `genesis` service serves no terms page and no site.

## Tests

- `terms/src/tests.rs` (native): the address, the words, the document, the policy,
  another issuer's token, the issuer's text.
- `ui/src/lib/terms-page.test.ts`, `lib.test.ts` (vitest): the page's rules (what it
  shows and what each button does in each standing), the return address, the wallet's
  `termsUrl`.
- Chain, through the tester: `Genesis/service/src/tests.rs`
  (`the_network_tokens_terms_are_served_on_the_issuers_host`); `service/src/issuer_tests.rs`
  (`example_issuers_serve_their_tokens_terms_at_the_one_address`: three example issuers,
  a plain account through `terms`, another issuer's token).
- Browser: `ui/e2e/terms.mjs` (needs a running chain; see its header).

## For review

1. **What does Reject do for an account that has not accepted the token?**
   Chosen: nothing is sent; the page says that such an account holds none of the token,
   that nothing of it can land in its balance, and that the network keeps no record of
   a refusal made before accepting. Why: the token service has no such record
   (`setState` needs the balance that `accept` opens; DECISIONS-FOR-REVIEW 18), and the
   service's rules were not to change. The "rejection in advance" the design has is the
   ISSUER's record about an account (`denyHolder`), only for a token whose issuer may
   choose its holders, and never possible for `psi`. The other choices: let `setState(reject)`
   be recorded for an account without a balance (a rule change: then a sender's payment
   is refused instead of waiting); or have the issuer record the rejection at the
   account's request (needs an action and a plugin on every issuer, and cannot exist
   for a token open to all).
2. **Reject by an account that has accepted is `setState(token, reject)`**, which can
   be changed back (the page then offers Accept, which is `setState(ask)`). The other
   choice: not offered at all on this page, left to the wallet's token page.
3. **Accept pairs no `setState`**: after accepting, payments wait to be claimed. The
   other choice: Accept also lets payments land (`setState(accept)`). (The sign-up did
   that for the network's token, as the account, until 6 December 2026; it accepts nothing for an account
   now: a new account's welcome payment waits, and this page is one of the two places
   where the account accepts `psi` before claiming it in the wallet.)
4. **The page is not shown to a visitor who is not signed in**: the node's gate sends
   every signed-out page load to sign in first. So a token's terms cannot be read
   before having an account. The other choice: the issuer makes its host public
   (`http-server.setPublic`), which then answers every request of that host to
   anybody, at the issuer's cost.
5. **Reading where the account stands asks the user first** (once per issuer's app, the
   permissions prompt, which leaves the page and returns). So a first visit shows
   "This page has not asked your wallet"; later visits say where the account stands as
   they load (a hint kept in the issuer origin's storage: the account's name and "1").
   The other choice: tell any app this one fact without asking (it was built so first
   and withdrawn: token numbers can be tried one after another).
6. **The issuer's own text is a file of its site**, which the issuer can replace at any
   time; the page does not say when it changed or show its hash. The settings above it
   are the chain's. The other choices: the text in the issuer's contract (changed only
   with its code); or the page shows the file's hash so that what was agreed to can be
   named.
7. **The wallet links by the token's name where it has one**, else by number
   (`termsUrl`, `ui/src/lib/issuer.ts`). A name never changes and never moves to another
   token, so a link by name lasts as one by number does. (This point was about symbols,
   which could move; there are none now.)
8. **The wallet keeps its own accept step** and adds the link to the terms page beside
   it (in the accept panel and in a token's details). The other choice: the wallet's
   step becomes only a link to the page.
9. **An issuer that is a plain account must send one action** (`registerServer`) before
   its page exists, and one more (`setOwnAddress(true)`) before a browser tab is served
   the page where the network has the dock; a token made in the wallet has no terms
   page until then. The other
   choice: the wallet sends it when a user creates their first token (needs the
   http-server's plugin, or an action of tokens that registers for the creator).
10. **The words for the issuer's rights are written twice** (TypeScript in the wallet,
    Rust in the page) and can drift. The other choice: the wallet shows the page's.
11. **The page's status is 404 for another issuer's token**, with the link in the body.
    The other choice: a redirect to the right issuer's address.
