# Vault

The key vault of a network, on an origin of its own: `vault.<root>`
(gofractally/psibase#2334). It is where an account's passkey is used, where
the account's keys are derived from it, and where the signing key is kept in
this browser. No app, no plugin and not Supervisor ever holds a key: they ask
the vault's frame, by message, for a signature.

The site is a small fixed set of its own files: no framework, no shared UI,
no plugin, nothing remote. The service account `vault` has no actions; it
only owns the site.

## Pages and their policies

Every page has `default-src 'none'; script-src 'self'; style-src 'self'
'unsafe-inline'; img-src 'self' data:; connect-src 'self'; base-uri 'none';
object-src 'none'`. They differ in two directives only (`postinstall.json`):

| Page | What it is | `frame-ancestors` | `form-action` |
|---|---|---|---|
| `/` (`index.html`) | The vault's own page: see, lock, back up or restore one account's vault; show or take in a recovery phrase, or destroy keys, when an app asked | `'none'` | `'none'` |
| `/passkey.html` | Where the account's passkey is used (sign-up, log-in, unlock, replacing a key); the visitor is sent here and back | `'none'` | `'none'` |
| `/frame.html` | The frame Supervisor talks to: signatures and the key store, by message; it shows nothing | `<root>` and `*.<root>` | `'none'` |
| `/cli-login.html` | Signs a terminal client in: hands the account's signing key, sealed, to a listener on this computer | `'none'` | `http://127.0.0.1:*` |
| `/grant.html` | On the way into an app, in a browser that keeps the vault's storage apart under each site: names the app and the account and gives the app's pages their keys, sealed to the vault's frame there | `'none'` | `'none'` |
| `/enter.html` | The frame of the node's entering page on an app's host: says whether a key is needed there, and takes the grant; it shows nothing | `*.<root>` | `'none'` |

`connect-src 'self'` holds everywhere: the vault's pages reach no other host.
`/cli-login.html` is the only page that may post a form, and only to this
computer. `/enter.html` has no style or image source at all: it is one script.

**`/enter.html` is a switch.** The node sends a visitor who is not signed in
to an app to the entering page (and so to this frame) only while the vault's
site serves this file (gofractally/psibase#2380). A vault that has the file
must have a frame that works.

## Two ways the frames work

A browser may keep this origin's storage apart under each site that frames it
(Safari does: gofractally/psibase#2376). Nothing here asks which browser it
is. The vault's own pages leave a mark in the vault's storage (`ui/src/place.ts`,
`store.ts markOwnPage`); a frame that finds the mark works on the vault's own
storage directly, as before. A frame that does not works from what the
vault's own page placed with it:

- under an app's pages, a **grant** (`ui/src/enter/grant.ts`): the account's
  signing key, the app's own secret `V_S` and settings key, the app's entries
  of the vault's state, a partition secret, the chain, account, app, epoch
  and time. It is made on `/grant.html`, sealed to a one-time key of the
  frame in the entering page (`enter/transport.ts`), and kept by the frame
  under a key the browser will not export (`enter/kept.ts`). V never leaves
  the vault's own storage.
- under Supervisor's sign-in page, what a passkey just unlocked, carried the
  same way from `/passkey.html` (`passkey/held.ts carried`).

A grant is dropped, never by age: when the account's **epoch** has moved past
it (signed out of the browser, the vault locked by its holder, keys destroyed:
`enter/epoch.ts`); when a newer one for the same account takes its place; and
a grant whose signing key is not the one the chain names is simply not the key
that is asked for, which leads the visitor round by the entering page again.

Grants of several accounts stay side by side under an app's pages: entering
the app as another account drops nobody's. The one placed last is who the app
was last entered as. Entering the app as an account whose grant is already
there fetches nothing and does not go by `/grant.html`: the frame says what it
holds in its request, by a tag for each account and no name
(`enter/transport.ts`); the vault's frame in the sign-in page signs, with the
account's own key, a statement that the app is entered as the account now
(`enter/statement.ts`, `pk/enter-as`); and the frame under the app verifies it
under the key in the grant it holds and notes that grant as placed now. The
page in between is believed in nothing.

To test the second way in a browser that shares storage, the vault has a
switch only its own origin can set (`localStorage` `psibase-vault.test.partitioned`
= `1`, read by `place.ts`): frames then keep their storage per top-level
origin. `e2e/partitioned.mjs` runs any browser suite that way;
`Supervisor/ui/e2e/partition.mjs` is the suite about it.

## What the vault depends on outside its own origin

The vault's pages ask their own host for these things, and nothing else:

1. `/common/chainid`, the chain's id (the keys are derived for one chain).

2. `/proxy/auth-sig/graphql`, **by the terminal hand-off only**
   (`/cli-login.html`; `ui/src/cli-login/chain-record.ts`). Before it hands a
   key to a terminal, the page reads what the chain says of the account now,
   so that the key handed over is the one the chain names and not whatever
   this browser happens to keep:

   ```graphql
   { account(name: "<name>") { state owner { key seq } active { key seq } } }
   ```

   That is the query `account` of auth-sig's query service,
   `packages/system/AuthSig/src/RAuthSig.cpp`.

   The hand-off depends on that query being **readable without a session**
   through the proxy on the vault's host. The node hands a proxied request to
   the other service as from nobody, and it takes a proxied request only from
   a browser that carries the network's visitor cookie (`__Secure-VISITOR`,
   which a browser has once it has signed in to anything on the network); a
   browser without it is answered 401.

   **This is a present fact, not a promise.** The chain's content is private
   by default, and what auth-sig answers a reader with no session may be
   narrowed. If it is, the hand-off stops working until it is given another
   way to learn the account's present key. It does not become unsafe: if the
   read is refused or fails in any way (401, 403, a server error, the request
   not arriving, an answer that is an error or is not a record, the query
   answering nothing), the page says so in words, asks for no passkey and
   hands over **nothing**. It never falls back to the key the vault keeps.
   The steps "the account's record cannot be read (…)" of
   `packages/user/Supervisor/ui/e2e/cli-login.mjs` hold this for each of
   those answers, and `ui/src/cli-login/chain-record.test.ts` holds it for
   the reader.

3. `/common/transit/<slot>` (`ui/src/transit.ts`): a value handed between two
   of the vault's documents that do not share storage. `PUT` leaves it,
   `POST …/take` takes it once; the node keeps it for the vault's host in a
   cookie no script reads (`__Host-TRANSIT-<slot>`, HttpOnly, two minutes) and
   takes requests from the vault's own origin only (gofractally/psibase#2380).
   Three slots: `key` (the sealed one-time key of a grant), `pk` (the same
   for what a passkey unlocked) and `chosen` (the note that the visitor
   pressed an account for an app on the sign-in page). Nothing secret is in
   the clear there: the first two are sealed to a key only their reader has.
   If the routes are missing or refuse, nothing is handed over and the
   visitor is told; there is no fallback to a cookie a script can read.

4. The node's **entering page** (`<app>.<root>/common/enter`, gofractally/
   psibase#2380), which frames `/enter.html` and speaks the messages written
   at the top of `ui/src/enter/frame.ts`.

5. `/proxy/auth-sig/graphql` once more, from `/grant.html`, only when it is
   opened without the account's key numbers (the sign-in page passes them).

Kept in a cookie by script, **provisionally**: an account's epoch
(`__Host-VE-<account>`, `ui/src/enter/epoch.ts`). It is not secret, and a
value that is missing or cannot be read counts as "moved on", which costs a
visit to the vault's page and gives nothing away. Where the epoch lives is
an open question of the design.

**Not built:** the copy of the vault record on the node. In a browser that
deletes a site's storage when the site is not visited (Safari, after seven
days), the vault record can vanish with every key made from it; the backup
file is then the only copy. `ui/src/store.ts nodeCopy` is the one place that
copy will be written from, and stores nothing today. Groups of apps
(gofractally/psibase#2381) are not built either: `ui/src/enter/groups.ts`
answers "in no group" for every app.

Besides that: Supervisor (`supervisor.<root>`) frames `/frame.html` and sends
visitors to `/passkey.html`; the link a terminal client prints names
`supervisor.<root>/cli-login.html`, which only sends the visitor on to the
vault's page with the fragment as it came.

## Updating the site by hand

A packaged install sets the pages' policies after the files (`postinstall.json`).
Uploading the site by hand (`psibase upload -r -S vault dist /`) does not: a
file uploaded again loses the policy of its own path and is served the
site-wide one, which forbids framing and form posts. `/frame.html` then
cannot be framed by Supervisor (sign-up stalls at the passkey) and
`/cli-login.html` cannot deliver to a terminal. After any upload by hand, push
the three `setcsp` actions of `postinstall.json` again. This holds until
gofractally/psibase#2369 is fixed (a path's policy belonging to the path).
