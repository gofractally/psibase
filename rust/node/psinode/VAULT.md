# The node's vault

PROPOSED, 2026-12-13, second text. Nothing here is built. It is what the
admin page (psibase-ea), x-files (social-42) and the C++ node (c-a6, selah)
build against. What is still open is in section 13.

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

Where things stand today, on both nodes: the passkey gates the admin login
only (#2395). Block-signing keys are written to `<db>/config` in the clear
or live on a PKCS #11 token. x-signup keeps provider secrets in the clear.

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

## 2. From the passkey to the unlock secret (the page's half)

1. The admin passkey is created with the PRF extension, as it is today.
   Some authenticators answer PRF only at a sign-in, so enrolment is a
   create followed by a sign-in; no PRF result at that sign-in fails
   enrolment in words: "this security key cannot unlock the node's keys;
   use another". No password fallback.
2. At sign-in the page asks for `prf.eval.first = "psibase node vault v1"`
   and gets 32 bytes, `prf`. It never sends `prf`: it makes
   `U = HKDF-SHA256(prf, info = "psibase node vault unlock v1")`.
3. `U` does not travel in the clear either (a node is often behind a
   proxy that ends TLS). The sign-in challenge the node gives carries a
   fresh P-256 public key of the node and a nonce; the page sends `U`
   sealed to it (ECDH, HKDF-SHA256, AES-256-GCM, the nonce in the context).
   A captured body cannot be read or replayed.
4. Unlock is part of the sign-in: the passkey's assertion and the sealed
   `U` arrive together, and the node unlocks only as it verifies that
   assertion, for that credential, from the admin page's own origin. A
   session of a chain account, or of another admin, cannot present a `U`.

## 3. The master key and the admins (the node's half)

- One master key `M`, 32 random bytes, drawn when the vault is made (the
  first admin's first sign-in). Never written in the clear.
- Each admin passkey has a sealing key pair made from its `U`. The vault
  file keeps, per admin: the credential id, the name it was enrolled with,
  the public key, and `M` sealed to it. Opening needs the private half,
  which exists only during that passkey's touch.
- A second admin: only a credential already enrolled as an admin passkey
  can be recorded, as "waiting", at its first sign-in. It unlocks nothing
  until an admin whose passkey is sealed approves it, with a fresh touch of
  the approver's passkey, while the vault is unlocked: then `M` is sealed
  to the new one. Never automatically.
- Approving or removing an admin, importing, exporting, rotating and
  setting a secret each need a session of a sealed admin's passkey and a
  fresh touch. A chain account appointed as admin (#2395) administers the
  node but never the vault.
- Removing an admin deletes its sealed copy; `M` is unchanged.
- The only admin's passkey lost: `M` is gone. The node gets a new vault
  and a new identity. The page says so and asks for a second admin as soon
  as the vault is made.

## 4. What is kept in it

Keys and secrets are named `<owner>.<name>`; the owner is `node` or a
node-local service's account. The node fixes who is asking: a service can
name only what begins with its own account.

- **Keys the vault makes.** As in the browser, a holder has key roots and
  its key in each use is derived from them; here the root is `M` and the
  use is the label and an epoch. Nothing is stored for such a key but its
  epoch. Rotation is two steps: prepare (the next epoch's public key can
  be read, so that it can be published) and activate; the current epoch
  can be read, and a signature can be asked for a named epoch.
- **Keys taken in** (`seal` with a key's text, as in the browser): an
  existing producer key. Kept as the module's key file, its passphrase a
  value made from `M`.
- **Secrets** somebody else must hold too (an OAuth client secret, a relay
  secret; text, kept as the bytes typed). Set by an admin; readable by the
  owning service only.
- **A key on a hardware token** (PKCS #11) is not in the vault: the token
  signs. The vault holds the token's PIN as a secret (`node.pkcs11.<token>`),
  in place of today's passphrase-encrypted file, so a token is unlocked by
  the same passkey touch.

The node's own: `node.block-signing` (P-256), `node.identity` (P-256;
peering and signed answers, #2529).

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
  takes it in with `seal`. Never a key in the clear on a node. Moving a
  node, and handing a key to a second node of the same operator, are this.

Added to the module for both homes, because a node-local service needs
them: `mac` (HMAC-SHA256, or HMAC-SHA1 for a relay credential, under a
derived MAC key or under the secret stored at the label), `secret` (the
stored secret, to its owner), `prepare` / `activate` (rotation), `epoch`.

## 6. What the admin page calls

Under the admin session, bodies never logged.

- `GET /native/admin/vault` → the state (`none` | `locked` | `unlocked`,
  since when, by whom); the admins (credential id, name, `sealed` or
  `waiting`); whether THIS session's credential is sealed, waiting or
  unknown; when it cannot unlock, why, in one sentence; while unlocked,
  the keys (label, curve, epoch, public key) and the secrets (label, set or
  not). No private half and no secret value, ever.
- Sign-in with the sealed `U` (section 2): makes the vault (`none`; the
  answer says it was MADE), unlocks it, or records the passkey as waiting.
- `POST /native/admin/vault/lock`; `.../admins/approve`, `.../admins/remove`;
  `.../secrets` and `.../secrets/remove` (text or hex); `.../import`;
  `.../export` (to a named public key); `.../prepare` and `.../activate`.

The key endpoints of today keep their shapes, on the vault:
`GET /native/admin/keys` lists the claims the node can sign blocks with
now (empty while locked); `POST /native/admin/keys` with no `device`
answers the claim of `node.block-signing` and writes nothing to the config
file; `keys/devices`, `keys/unlock`, `keys/lock` are the tokens', as now,
with the PIN kept by the vault.

## 7. What a node-local service calls

One host function, importable only by node-local services (the `local`
scope of `host-api.json`): the service hands the vault a `Request` and is
given the `Reply`, as a page's plugin does through the broker. The node
puts the caller's account in front of every name, so a service reaches
only its own. It is never a database write and never aborts: the reply
says ok, locked (or no vault), or nothing under this name, and the service
answers its own caller in words (x-signup: sign-up is closed; x-files: 503
for what needs a signature, reads go on). Public keys are cached by label
and epoch.

A service may send: `spki`/`public`, `sign`, `app-sign`, `app-decap`,
`mac`, `secret`, `epoch`, `unlocked`. Not `seal`, `export`, `lock`, the
rotation steps or anything of the admins: those are an admin's.

x-files: `x-files.host` (secp256k1, signs digests), `x-files.nonce` (MAC),
`x-files.relay` (a text secret used through `mac` with HMAC-SHA1).
x-signup: its provider secrets under `x-signup.*`.

## 8. Before a key is set

A node whose chain is not booted and whose vault is `none` or `locked`
opens only the admin listener and serves only the setup page. No other
listener, no transaction, no peer. First start: sign in (the vault is
made), boot with the vault's block-signing claim as the producer's key,
then the listeners open. A chain is never left with a producer on
`auth-any`.

## 9. Development and tests

- `--dev-keyless`: no vault, the keyless boot, every listener open. By
  name only; the setup page never produces it.
- `--dev-vault-secret <hex>`: a development node makes and unlocks its
  vault from this value with no passkey, for headless walks of services
  that sign. Refused together with a TLS listener on a public address.
- psitest answers the vault call with a fixed test master, so chain tests
  of a node-local service sign and open without a node.

## 10. A locked node after a restart (decided)

It syncs, validates and serves what needs no key. It does not produce
(its slots are missed), does not sign answers, and services answer
"locked" for what needs the vault. The admin page shows it first. The
vault stays unlocked when the admin signs out: it must, for blocks.

## 11. What moves

- The producer key: from `key =` in the config file and `--key` to
  `node.block-signing`; an existing key is imported once through the admin
  page (decided). A config file with a key in it then stops the node with
  one line saying so.
- The passphrase-encrypted `secrets` file (token PINs): into the vault.
- x-signup's provider secrets; x-files' host key (not landed); the node's
  identity of #2529.

## 12. Order of building (Rust first)

1. The vault on the node: the module linked in, `M` and the admins, the
   file, the sign-in unlock, the admin endpoints, the key endpoints on it,
   the producer signing with it. Fixed vectors for every derivation, so
   the C++ node makes the same keys from the same `U`.
2. The module's added methods (`mac`, `secret`, rotation) and the host
   function for node-local services; psitest's test master.
3. Listeners closed until a key is set; the development options.
4. The config-file key path removed; token PINs moved.

The admin page's half follows 1; x-signup and x-files follow 2. The
methods of key roots come with social-42's landing; step 1 does not wait
for it (the node's own two keys need only `sign` and `spki`).

## 13. Open

1. Export to another enclave: to any public key an admin names, or only
   to a vault that proves what it is (another node's vault key registered
   on chain; a person's vault)?
2. Key agreement for a service (x-files orders), if the owner chooses it:
   its own label and a method that keeps the shared secret inside.
