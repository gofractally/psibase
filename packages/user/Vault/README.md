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

`connect-src 'self'` holds everywhere: the vault's pages reach no other host.
`/cli-login.html` is the only page that may post a form, and only to this
computer.

## What the vault depends on outside its own origin

The vault's pages ask their own host for two things, and nothing else:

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
