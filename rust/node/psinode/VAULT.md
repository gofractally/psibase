# The node's vault

PROPOSED, 2026-12-13, third text. Built so far: the vault's core, the
crate `rust/node/psinode-vault` (sections 2 to 5, with the vectors every
derivation is fixed by). Not built: anything that calls it (the host
function, x-admin's routes and the page, the node's signing through it).
It is what the admin page (psibase-ea), x-files (social-42) and the C++
node (c-a6, selah) build against. What is still open is in section 13.

## 0. The owner's rules (2026-12-13, his words)

- "the vault on the node should be very similar to the vault service in
  the browser in the API and features it supports... the only difference
  is where it lives and its backend... but the overall features of holding
  keys for apps and local services, importing and exporting to another
  enclave, and signing and encrypting data with the keys remains."
- "The intended design is all node-local services use a node-local vault
  which is unlocked by the passkey; if they are getting a private key from
  anywhere else they are doing it wrong."
- "A second admin has the active key encrypted to their key via the first
  admin... it still stays in vault. The private key can be stored encrypted
  by the passkey itself."
- "no other ports should be open no actions accepted until a key is set."
- "we can have dev tests that work keyless".
- Answered to the first text: a locked node after a restart syncs and
  serves reads; hardware tokens (PKCS #11) stay as an option; a secret that
  must be presented to an outside party may be handed to the one service
  that owns it; an existing producer key is imported once.

Where things stand today, on the Rust node (2026-12-14): the node's keys
are the vault's. A node made at the admin page (Create) has no key in
`<db>/config`: its identity, its producer account's key and its
block-signing key are vault keys, usable only while the vault is unlocked.
The `--key` option and PKCS #11 tokens still exist (the test harnesses
start nodes with `--key`). x-signup keeps no provider secret: a provider's
client secret is a vault secret `x-signup.<provider>`, set at the admin
page with a touch, read by x-signup each time it is used, and never in its
configuration. What still carries such a secret in the clear, and the
direction after the demo chain, is gofractally/psibase#2541.

## 1. One vault, two homes

The vault is `rust/psibase_vault`: one module, one packed `Request` in and
one `Reply` out, no imports. In a browser it runs at `vault.<network>`, in
a terminal as a process of clpsi. On a node it is the SAME module with the
same methods, linked into the node. What differs is only the home:

| | browser / terminal | node |
|---|---|---|
| who may send it a request | the broker's policy | the node: for the admin page, for the node itself, for a node-local service (section 7) |
| where a key's file is kept | the host's storage | `<db>/vault` |
| what unlocks | the person's passphrase or passkey | an admin's passkey (sections 2, 3) |
| whose keys | a person's accounts, and their keys in each app | the node's, and each node-local service's |

A method the node needs and the vault does not have yet is added to the
module, for both homes (section 5), never to the node alone.

A node's vault has three states: `none` (never made), `locked` (a file,
nothing in memory), `unlocked` (since a passkey touch by an enrolled
admin). A node starts `none` or `locked`. Locking or stopping forgets
everything in memory.

## 2. From the passkey to the unlock secret

The passkey's assertion is verified by x-admin (a service), not by the
node, and x-admin can be replaced by an admin. So the vault does not take
x-admin's word for a touch: it takes the unlock secret itself, which only
the passkey can give.

1. The admin passkey is created with the PRF extension, as it is today.
   Some authenticators answer PRF only at a sign-in, so enrolment is a
   create followed by a sign-in; no PRF result at that sign-in fails
   enrolment in words: "this security key cannot unlock the node's keys;
   use another". No password fallback.
2. At a sign-in the page asks for `prf.eval.first = "psibase node vault v1"`
   and gets 32 bytes, `prf`. It never sends `prf`: it makes
   `U = HKDF-SHA256(prf, salt empty, info "psibase node vault unlock v1")`.
3. `U` does not travel in the clear either (a node is often behind a
   proxy that ends TLS). x-admin asks the vault for a **challenge** when
   it makes the sign-in challenge: a fresh P-256 public key of the node
   (65 bytes) and a nonce (32 bytes), good once, for five minutes. The
   page sends `U` in a **box** to that key with the nonce as context.
4. A box, here and everywhere in the vault: the sender's fresh P-256
   point (65 bytes, uncompressed), a nonce (12), and AES-256-GCM of the
   plaintext, with the context as associated data, under
   `HKDF-SHA256(ECDH x coordinate, salt = context, info = purpose ‖
   sender's point ‖ recipient's point)`. Purposes: "psibase node vault
   unlock box v1" (`U` to a challenge), "psibase node vault master v1"
   (`M` to an admin, context the credential id), "psibase node vault
   export v1" (a key to another vault, context its label).
5. **Unlock** is part of the sign-in: x-admin hands the vault the
   credential id, the name it is enrolled under, the nonce and the box in
   the same request in which it verifies the assertion, from the admin
   page's own origin. A session of a chain account cannot present a `U`.
6. A **touch** is the same thing again for one admin operation: a fresh
   challenge, and the acting admin's `U` boxed to it. The vault opens that
   admin's sealed copy of `M` with it and goes on only if it opens to the
   master key in use. One more passkey `get()` for each such press.
7. A wrong `U`, a passkey that is not sealed and a box that does not open
   are one refusal, "this passkey cannot unlock the node's vault"; after
   three in a row the vault makes the next try wait (1 s, doubling to
   64 s), whoever asks.

### A secret key in a passkey's place (gofractally/psibase#3019)

The node's admin can be a **secret key** instead of a passkey: 32 random
bytes, which the admin page makes or the person brings, read and written
as a WIF key and never as hex. The page uses them when they are typed and
keeps nothing of them; they are asked for again at every sign-in and
every change to the vault. It is a second choice on the page ("Other
options"); the passkey stays the first.

- The 32 bytes stand exactly where `prf` stands in step 2:
  `U = HKDF-SHA256(key, salt empty, info "psibase node vault unlock v1")`.
  Steps 3 to 7 are unchanged. The vault is shown the same `U` in the same
  box and cannot tell a secret key from a passkey; a touch (step 6) is
  the key typed again.
- A passkey also signs its admin in, and a secret key has to do that too.
  The page makes a **sign-in key** from the same 32 bytes: the P-256
  private key derived as section 3 derives one, from the 32 bytes with
  info "psibase node admin key sign-in v1". x-admin keeps its public half
  (DER SubjectPublicKeyInfo) where it keeps a passkey's public key, and
  the SHA-256 of that public half is the admin's identifier: it stands
  wherever a passkey's credential id does, in x-admin's session and as
  the vault's credential id.
- `U` and the sign-in key are each derived from the 32 bytes under its
  own label. Neither is the 32 bytes themselves, neither is derived from
  the other, and the 32 bytes never leave the page. So what x-admin keeps
  opens nothing in the vault, and `U`, which the node holds for the
  moment of a touch, signs nobody in.
- The proof, at a sign-in and when the admin is first set up (behind the
  same one-time password as a passkey's enrolment, with one count of
  wrong tries for both), is the sign-in key's signature (ECDSA with
  SHA-256, r then s) over: "psibase node admin key proof v1", the purpose
  ("enroll" or "sign-in"), the admin host and the one-time challenge as
  text, each followed by a zero byte, then the SHA-256 of the box sent in
  the same request (of nothing, if there is none). It is good for that
  one challenge, that purpose, that host and that box. x-admin checks it
  before the vault is asked anything, so a request without the key uses
  up none of the vault's wrong tries (step 7).
- The host in the proof is the admin page's own, as the browser has it
  (its name without a port), and x-admin checks the proof against the
  host the request came to (without its port). The page never signs a
  host that an answer names: the challenge's answer says which admin host
  gave it, and where that is not the page's own host the page signs
  nothing and seals nothing ("This page is not the admin page of the node
  that answered."). A passkey has the same from the browser, which gives
  an assertion only for the page's own host.
- x-admin keeps one admin, of one kind. Its state says which, and the
  routes of the other kind refuse in words.
- Nothing made from the key is told to anybody who is not signed in with
  it: not the public half of the sign-in key, and not the identifier. A
  key a person chose can be well formed and still be guessed, and either
  value lets a guess be tested without asking the node.
- What a copy of the node's disk gives: the vault file has, for each
  admin, a public key made from `U` (section 3), and x-admin's database
  has the sign-in key's public half. Each lets a guess at the 32 bytes be
  tested without the node. Against 32 random bytes that is no use;
  against a key made from a phrase it is. The page says so where a
  person gives a key of their own.
- The numbers are in `rust/node/psinode-vault/admin-key-vectors.json`,
  written by the crate's test `admin_key_vectors` and read by the admin
  page's test, x-admin's and the node's.

## 3. The master key and the admins (the node's half)

- One master key `M`, 32 random bytes, drawn when the vault is made (the
  first admin's first sign-in). Never written in the clear.
- Each admin passkey has a sealing key pair made from its `U` (the P-256
  key derived with info "psibase node vault admin v1"). The vault file
  keeps, per admin: the credential id, the name it was enrolled with, the
  public key, and `M` in a box to it. Opening needs the private half,
  which exists only during that passkey's touch. The file also keeps
  `HMAC-SHA256(M, "psibase node vault check v1")`: a copy that opens to
  anything else is refused.
- A private key is derived as: HKDF-SHA256(key material, salt empty, info
  ‖ one counter byte from 0) until the 32 bytes are a scalar of the curve.
- A second admin: only a credential already enrolled as an admin passkey
  can be recorded, as "waiting", at its first sign-in. It unlocks nothing
  until an admin whose passkey is sealed approves it, with a fresh touch of
  the approver's passkey, while the vault is unlocked: then `M` is sealed
  to the new one. Never automatically.
- Approving or removing an admin, importing, exporting, rotating and
  setting or removing a secret each need a touch (section 2) of a sealed
  admin, checked by the vault itself, and a session of that admin's
  passkey, checked by x-admin. Reading the state and locking need neither
  touch. A chain account appointed as admin (#2395) administers the node
  but never the vault.
- Removing an admin deletes its sealed copy; `M` is unchanged. The last
  sealed copy cannot be removed.
- The only admin's passkey lost: `M` is gone. The node gets a new vault
  and a new identity. The page says so and asks for a second admin as soon
  as the vault is made.

## 4. What is kept in it

Keys and secrets are named `<owner>.<name>`; the owner is `node` or a
node-local service's account. The node fixes who is asking: a service can
name only what begins with its own account.

- **Keys the vault makes.** As in the browser, a holder has key roots and
  its key in each use is derived from them; here the root is `M` and the
  use is the label and an epoch (info "psibase node vault key v1" NUL
  curve NUL label NUL epoch in decimal; P-256 today, secp256k1 with the
  module's additions). Nothing is stored for such a key but its epoch. Rotation is two steps: prepare (the next epoch's public key can
  be read, so that it can be published) and activate; the current epoch
  can be read, and a signature can be asked for a named epoch.
- **Keys taken in** (`seal` with a key's text, as in the browser): an
  existing producer key. Kept as the module's key file, its passphrase a
  value made from `M` and the label; the module knows it by the label
  with `_` for `.`.
- **Secrets** somebody else must hold too (an OAuth client secret, a relay
  secret; text, kept as the bytes typed). Set by an admin; readable by the
  owning service only.
- **A key on a hardware token** (PKCS #11) is not in the vault: the token
  signs. The vault holds the token's PIN as a secret (`node.pkcs11.<token>`),
  in place of today's passphrase-encrypted file, so a token is unlocked by
  the same passkey touch.

The node's own: `node.block-signing` (P-256), `node.identity` (P-256;
peering and signed answers, #2529).

Keys that sign for an ACCOUNT: `node.account.<name>` (P-256). The owner's
rule (2026-12-13): "the founder's key starts as the producers key, but
after chain boot it updates to their passkey from the hosted vault." One
such key is used, `node.account.producer`: the chain is booted with
`psibase boot --producer-account-key <its public key>`, which makes the
account `fndrkey` on auth-sig with that key and leaves the producer's
account on auth-delegate, owned by `fndrkey`. Until the person has a key
of their own, what the operator does on chain as the producer's account
is signed with it through `sign-as-accounts`, after an admin's touch each
time. After boot the person makes the account's passkey in the chain's
Vault, and ONE transaction sent as the producer's account and signed with
`node.account.producer` moves the account to the passkey's key
(auth-sig `setKeys`, then accounts `setAuthServ` to auth-sig). Nothing
waits: the account was never on auth-sig, so no owner change is pending.
From then on no key of the node can act for the account, `fndrkey` owns
nothing, and the vault's key may be forgotten. (A recovery partner held by
the node was the first plan; auth-sig cannot name a partner at boot
without pausing the account for an hour, so there is none.) These keys
are not the block-signing key, which signs blocks and nothing else, and no
service can name them: only x-admin asks.

The node signs blocks with `node.block-signing` alone: the epoch that
signs, and the prepared one while a key change is under way (that is the
"several keys at once" of a key change). A key taken in at that label may
be P-256 or secp256k1. A second block key under another label is not
planned; say if a producer needs one.

Not in the vault, and why: the TLS listener's private key (`tls-key`)
stays a file. The listener must be up before any passkey can be touched,
and that key signs nothing of the chain.

A signature of a key the vault holds is deterministic (RFC 6979). A
token's need not be, so nothing may be built on a producer's signature
being reproducible.

## 5. The methods

The module's, as in the browser: `seal`, `open`, `export`, `public`,
`unlocked`, `spki`, `sign`, `lock`; and, with key roots (on the way to
head with social-42's key-roots work), `roots-hold`, `roots-held`,
`roots-forget`, `app-sign`, `app-decap`. On a node the "account" of the
app methods is the owner of the label and the "app" is the label.

- **Sign**: a 32-byte digest in, `r‖s` out, low `s`, deterministic
  (RFC 6979), P-256 or secp256k1.
- **Encrypt**: `app-decap` opens what was sealed to the holder's public
  key in that use; sealing to a public key needs no vault.
- **Export to another enclave**: `export` wraps a key to the public key of
  the vault that is to receive it (another node's, or a person's), which
  takes it in with `seal`. To any public key the admin names, with a
  touch (decided by the owner, 2026-12-13). Never a key in the clear on a node. Moving a
  node, and handing a key to a second node of the same operator, are this.

Added to the module for both homes, because a node-local service needs
them: `mac` (HMAC-SHA256, or HMAC-SHA1 for a relay credential, under a
derived MAC key or under the secret stored at the label), `secret` (the
stored secret, to its owner), `prepare` / `activate` (rotation), `epoch`.

## 6. What the admin page calls

The page talks to x-admin, under the admin session; x-admin calls the
vault's host function (section 7) with the admin methods, which the node
gives to x-admin alone. Paths are x-admin's own. Bodies are never logged.

| method | needs | does |
|---|---|---|
| `challenge` | the kind: a sign-in's or a touch's | a fresh node key and nonce (section 2). The two kinds are kept apart (16 outstanding of each), so that sign-ins, which anybody begins, cannot push out an admin's touch; one kind is not taken for the other |
| `unlock` | credential id, enrolled name, nonce, box | makes the vault on a node that has none (the reply says MADE), unlocks it, or records the passkey as waiting; x-admin passes only a credential that is enrolled as an admin passkey |
| `state` | | `none`, `locked` or `unlocked`; the admins (credential id, name, sealed or waiting); while unlocked the keys (label, curve, epoch, prepared, taken in or made, public key) and the labels of the secrets. No private half and no secret's value, ever |
| `lock` | | forgets everything in memory: the keys, every grant, and every challenge of the touch kind (a touch made before a lock does nothing after the next unlock). A sign-in's challenges stay |
| `approve`, `remove-admin` | a touch, a credential id | gives a waiting passkey the master key; takes a copy away |
| `set-secret`, `remove-secret` | a touch, a label (and the value) | |
| `import` | a touch, a label, the key's text | the label is that key from here on |
| `export` | a touch, a label, the receiving vault's public key | the key's text in a box to it |
| `prepare`, `activate` | a touch, a label | rotation, two steps |
| `account-key` | a label `node.account.<name>` | that key's public key, the key made at the first ask |
| `sign-as-accounts` | a touch, labels `node.account.<name>` separated by commas, a 32-byte digest | the digest signed by each, 64 bytes each, in that order |
| `grant-signature` | a touch, labels `node.account.<name>` separated by commas, a purpose (1 to 64 lower-case letters, digits and `-`), a 32-byte binding | the touch is spent on ONE signing to come, by exactly those labels in that order, for that purpose, bound to that value. Kept in memory for 10 minutes, at most 8 at once; the same three again replace the first; gone at a lock |
| `sign-granted` | NO touch: the labels, the purpose, the binding, a 32-byte digest | if exactly that was granted and is unused and not too old: the digest signed by each, 64 bytes each, and the grant is used up. Anything else is refused and uses up nothing |

A grant is for an act that finishes when no admin is at the page (the
browser has gone to another page and come back): the touch is taken when
the admin says so and is spent at once, so nothing the browser holds
afterwards can be used for anything. The binding is the asker's: the hash
of its own record of the act. The vault cannot see that the digest is what
the grant was made for; that is x-admin's SERVICE to see to, which builds
what it signs. So `sign-granted` and `grant-signature` are never passed
through to a browser by name: the service makes the grant in its own
handler and redeems it in its own.

A grant carries no session of its own: the vault knows the labels, the
purpose and the binding, not which admin's session asked. WHICH session
may redeem a grant is the caller's check (x-admin keeps the session with
its own record of the act). That holds while x-admin is the only caller
of the vault's admin methods; a second caller would need the vault to
keep the asker with the grant.

x-admin adds what the page needs to say: whether THIS session's
credential is sealed, waiting or unknown, and why it cannot unlock.

The key endpoints of today keep their shapes and are the node's own, on
the vault: `GET /native/admin/keys` lists the claims the node can sign
blocks with now (empty while locked); `POST /native/admin/keys` with no
`device` answers the claim of `node.block-signing` and writes nothing to
the config file; `keys/devices`, `keys/unlock`, `keys/lock` are the
tokens', as now, with the PIN kept by the vault.

## 7. What a node-local service calls

One host function, importable only by node-local services (the `local`
scope of `host-api.json`): the service hands the vault a `Request` and is
given the `Reply`, as a page's plugin does through the broker. x-admin
uses the same function for the admin methods of section 6. The node
puts the caller's account in front of every name, so a service reaches
only its own. It is never a database write and never aborts: the reply
says ok, locked (or no vault), or nothing under this name, and the service
answers its own caller in words (x-signup: sign-up is closed; x-files: 503
for what needs a signature, reads go on). Public keys are cached by label
and epoch.

A service may send, today: `spki`, `sign`, `mac`, `secret`, `epoch`,
`unlocked`. With the module's key-roots methods (after they are on head):
`app-sign` and `app-decap` too. Anything else from a service, `seal`,
`export`, `lock`, the rotation steps and everything of the admins
included, is answered "<method> is not a method a service may ask of the
vault", whatever state the vault is in (that is said before "the node has
no vault yet", which is the answer of the key methods on a node that has
none; `unlocked` answers false there, with no error). A vault whose file
cannot be used (damaged, another version) answers everything with that
reason, shows the state `damaged`, makes nothing and writes nothing; the
node logs it as an error at start.

The host function is `vault` (`doc/consensus/host-api.md`, section 17).
Which field of the `Request` carries what (`psinode-vault`, `handle`):

| method | request | reply |
|---|---|---|
| `unlocked` | | `flag` |
| `spki` | `name`; `text` an epoch in decimal, or empty for the one that signs | `bytes` the public key, DER |
| `sign` | `name`, `bytes` a 32-byte digest, `text` as for `spki` | `bytes` r and s |
| `mac` | `name`, `bytes` the data | `bytes` HMAC-SHA256 |
| `secret` | `name` | `flag` whether there is one, `bytes` its value |
| `epoch` | `name` | `text` the epoch that signs, `flag` whether the next is prepared |

`spki`, `sign` and `epoch` make the service's key at their first use (a
key the vault derives; nothing secret is made by naming it). For x-admin
alone, with whole labels in `name`; a touch is `passphrase` the acting
credential's id in hex, `entropy` the challenge's nonce, `file` the box:

| method | request | reply |
|---|---|---|
| `challenge` | `text` empty for a sign-in, `touch` for a touch | `bytes` the node's point (65) and the nonce (32) |
| `unlock` | a touch, `name` the name the passkey is enrolled under | `text` `made`, `unlocked` or `waiting` |
| `state` | | `text` JSON: `state`, `admins`, `keys`, `secrets` |
| `lock` | | |
| `approve`, `remove-admin` | a touch, `text` the other credential's id in hex | |

A removed passkey's sign-in is refused ("this passkey was removed from the
node's vault") and leaves no request to approve; `approve` of a removed
credential lets it ask again (its next sign-in waits, as a new one's).
A vault whose only passkey is lost cannot be opened: its keys are gone,
and the node goes on only with a new vault (the file `<db>/vault`
removed by hand). x-admin refuses to forget the passkey
(`--admin-reset-passkey`) while a vault exists.

| `set-secret` | a touch, `name`, `bytes` the value | |
| `remove-secret`, `prepare`, `activate` | a touch, `name` | |
| `import` | a touch, `name`, `text` the key (PEM or WIF) | |
| `export` | a touch, `name`, `bytes` the receiving point (65) | `bytes` the box |

x-files: `x-files.host` (secp256k1, signs digests), `x-files.nonce` (MAC),
`x-files.relay` (a text secret used through `mac` with HMAC-SHA1).
x-signup: its provider secrets under `x-signup.*`.

## 8. Before a key is set

The owner, 2026-12-13: "any node that needs a key should not do anything
until it has that key, and all nodes need a key to authenticate to the
servers they download from."

So every node has a key: `node.identity`, which it proves to the peers it
connects to and which they prove to it (#2529; not built: today a peer
says a random node id and nothing is signed). A producer has
`node.block-signing` besides. There is no node that needs no key, and no
headless follower.

A node whose vault is `none` or `locked` opens its listeners as configured
and answers on them only x-admin's host (the setup page and the sign-in),
503 for every other host; no transaction, no peer, no sync (neither node
has a separate admin listener). A passkey needs https or localhost in the
browser, so the sign-in is over the node's TLS listener or a tunnel to
loopback.

Built in psinode-rs: the 503 on every host but x-admin's (any name whose
first label is `x-admin`: what is served under it is x-admin's), with
`Retry-After: 10`, except that a request for a document (`GET` or `HEAD`
with `Sec-Fetch-Dest: document`, or without that header and with
`text/html` in `Accept`) at one of the node's own host names or at `www.`
under one is answered `302` to `x-admin.` under that name on the same
port, with `Cache-Control: no-store` (the owner, 2026-12-13: "the main www
and psiber.net page should redirect to x-admin in this mode as well"; an
app's host, a script and a query keep the 503, so nothing half-renders);
no outgoing connection (a service's `socketOpen` fails
as a connection that could not be made, so x-peers tries again by its
timer and connects once the vault is unlocked); and no producer's name
(the node takes the configured name when the vault is unlocked and gives
it up when it is locked). Not built: peer authentication.

First start of a node that is to boot a chain: sign in (the vault is
made), boot with the vault's block-signing claim as the producer's key,
then the node serves. A chain is never left with a producer on `auth-any`.
First start of a node that is to follow: sign in (the vault is made), then
it connects to its peers with its identity.

## 8a. No plain HTTP on a port

The owner, 2026-12-13: "we shouldn't serve anything over plain http";
"the port for http should only be open while expecting a key handoff,
otherwise even localhost should refuse http"; "a proxy on unix sockets
where the proxy serves https is acceptable... I think."

Of a port of plain HTTP that only redirects to https: "redirect is ok".

So a TCP listener of the node is HTTPS, on loopback too (a loopback port
is reached by every process of the machine and by any page open in a
browser on it). A `listen` that is plain HTTP on TCP serves nothing:
beside an HTTPS listener it answers every request with a 308 to the same
host and target over https (the HTTPS listener's port), and with no HTTPS
listener the node refuses to start. What is not HTTPS is a UNIX socket, which is no port: the tests,
the tools of the same machine, and a proxy that serves HTTPS and forwards
to the socket. The certificate comes first: "the ssl cert must be specified in
config before starting a node on commandline" (the owner, the same day).
A node started without one says so and stops (`listen = https://<addr>
needs a certificate: set tls-cert and tls-key`); the configuration a new
node is given has an https listener and no certificate, for the person
to fill in. So there is no port of plain HTTP for the first sign-in
either, on any address. (The port of a web to CLI key handoff is the
CLI's own, not the node's.) A listener added through x-admin's
configuration is opened at the next start, and is refused there.

## 9. Development and tests

- `--insecure-test-mode` (the command line only, the whole name; not a
  config-file setting): FOR DEVELOPMENT AND TESTS ONLY. The node makes or
  unlocks its vault at start from a value that every build has
  (`psinode_vault::INSECURE_TEST_SECRET`), with no passkey, and asks for
  no admin's touch: a method that needs one is done without it. Its keys
  protect nothing. It breaks the rule of section 0 on purpose, so that
  tests keep working over UNIX sockets. So that nobody does this by
  accident: the node refuses to start with it if any listener is on an
  address beyond this machine (anything but a UNIX socket, 127.0.0.0/8
  or ::1), and if any of its hosts is a name others resolve (a name with
  a dot that is not under `.localhost` or `lvh.me`, the names for this
  machine: a node behind a reverse proxy listens here alone and is
  reached by everybody); it logs a warning at
  every start; and the vault's state says `development: true` for as
  long as that unlock lasts, which the admin page shows. A vault that a
  passkey made is not unlocked by it: the node says so and stops. These
  checks catch the usual mistakes; they do not make the option safe (a
  proxy can give a node any name), which is why it is not for a node
  that is not a developer's own.
- Who changes a test node's vault: any request that passes x-admin's
  admin check, with no touch. That is the node's socket, a chain account
  appointed as admin, and an admin who signed in from a browser with a
  passkey or a secret key. A passkey or a key that is set up on a test
  node is recorded by its vault and waits there (the vault was made by
  the option, and nobody approves it), so a touch of it would be none the
  vault takes: x-admin asks its session for none, and the admin page
  sends none. It goes by the vault's word `development` and by nothing
  about the request. On a node whose vault does not say it, nothing of
  this applies: a session changes nothing without its touch, and a chain
  account appointed as admin never administers the vault (section 3).
- `PSINODE_DEV_VAULT_SECRET`, the variable that did this before the
  option, is refused by name: a node that finds it in its environment
  says so and stops.
- The walk of the production mode (a passkey enrolled, the vault made
  and unlocked by it, a touch for every admin method) is tested on its
  own, with a virtual authenticator: the option is never a stand-in for
  it. A
  node that others reach is unlocked by an admin's passkey and by nothing
  else.
- A chain whose producers have no block signing key is a test chain:
  only a node started with `--insecure-test-mode` boots one. A node
  whose vault an admin unlocked refuses a boot that names no producer, or
  a producer without a key (a node whose vault is not unlocked has no
  producer's name and boots nothing) ("the boot gives producer NAME no block signing key: only a test
  node (--insecure-test-mode) boots such a chain").
- psitest-rs: a new chain has no vault, as a node nobody signed in to. A
  test asks for one with the tester function `testerVault(chain, mode)`
  (`Chain::unlock_vault` and `lock_vault` in the Rust SDK): mode 1 makes
  it the first time and unlocks it with the tester's fixed secret, mode 2
  locks it. So a chain test of a node-local service signs and opens
  without a node, and shows the locked and the no-vault answers too. The
  master key is made at random with the vault, as on a node: a test reads
  the public key from the vault and does not expect a fixed one. No admin
  method is reachable from a chain test (no typed secret can be set
  there yet).

## 10. A locked node after a restart

It does nothing but answer x-admin's host until an admin signs in: it has
no key, so it does not connect to peers, does not sync, does not serve,
does not produce (section 8; this replaces the earlier answer that a
locked node syncs and serves reads, which the owner's sentence of section
8 overrules). The admin page is what it shows. Every restart of every
node therefore needs one passkey touch before the node is back; a
producer's slots are missed until then.

The vault stays unlocked when the admin signs out: it must, for blocks
and for the node's peers.

## 11. What moves

- The producer key: from `key =` in the config file and `--key` to
  `node.block-signing`; an existing key is imported once through the admin
  page (decided). The order for a node that has `key =` today:
  1. the new node starts with the key in its config file as before and
     signs with it (both ways exist for this one step);
  2. an admin signs in, which makes the vault, and imports the key at
     `node.block-signing` (the node offers the key of its config file; the
     admin does not type it);
  3. the node rewrites the config file without the key and signs from the
     vault; the claim is the same, so the chain sees nothing.
  After the release that does this, a config file with a key in it stops
  the node with one line saying so.
- The passphrase-encrypted `secrets` file (token PINs): into the vault.
  `--passphrase-file` and `PSIBASE_PASSPHRASE` go with it: a node no
  longer unlocks its tokens by itself at start. After a restart a token
  is locked until a passkey touch, as every other key of the node.
- x-signup's provider secrets; x-files' host key (not landed); the node's
  identity of #2529.
- XKeys (`packages/local/XKeys`): DONE. It kept private keys in its
  node-local table for the services that called it. It keeps none now: a
  node service asks the vault for itself (a key under its own label, the
  public key and a signature), and what is left of XKeys is the one call
  that needs its privilege, `askAs`: asking a chain service something as
  an account whose key the caller holds in the vault.

`POST /native/admin/keys/prove` while the vault is locked: as today for a
key the node does not hold, 404 with the reason, the reason being that
the node's vault is locked.

## 12. Order of building (Rust first)

1. The vault on the node. Done: the core (`psinode-vault`: `M` and the
   admins, the file, challenge, unlock and touch, the keys it makes,
   secrets, MACs, rotation, keys taken in through the module, export),
   with fixed vectors for every derivation in its tests, so the C++ node
   makes the same keys from the same `U`; the host function with
   x-admin's methods; the node signing blocks with `node.block-signing`
   (its claim is among `GET /native/admin/keys` while the vault is
   unlocked; `test_vault.py`). To do: `POST /native/admin/keys` answering
   the vault's claim.
2. The module's added methods (`mac`, `secret`, rotation) and the host
   function for node-local services; psitest's test master.
3. Listeners closed until a key is set; the development options.
4. The config-file key path removed; token PINs moved.

The admin page's half follows 1; x-signup and x-files follow 2. The
methods of key roots come with social-42's landing; step 1 does not wait
for it (the node's own two keys need only `sign` and `spki`).

## 13. Open

1. Key agreement for a service (x-files orders), if the owner chooses it:
   its own label and a method that keeps the shared secret inside.
2. What a peer does with a node's identity once it is proven: which
   identities a node accepts (any that proves its key; those an admin
   lists; those registered on chain), and what an unknown one is
   answered. #2529; the owner's to say.
3. `--insecure-test-mode`'s refusals when `listen` or `host` change while
   the node runs (`PUT /config`). Proposed: while a development unlock
   lasts, a change over HTTP that would make the node public is refused
   with the words of the start refusal. Not built.
4. How the C++ node gets its vault: it links this crate behind a small C
   interface (bytes in, bytes out) rather than a second implementation of
   key handling; one static library for all of the node's Rust.
