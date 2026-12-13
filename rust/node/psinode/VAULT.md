# The node's vault

PROPOSED, 2026-12-13. Nothing here is built. It is the text the admin page
(psibase-ea), x-files (social-42) and the C++ node (c-a6, selah) build
against once the owner has read it. Open questions are in section 12.

## 0. The owner's rules it follows (2026-12-13, his words)

- "The intended design is all node-local services use a node-local vault
  which is unlocked by the passkey; if they are getting a private key from
  anywhere else they are doing it wrong."
- "A second admin has the active key encrypted to their key via the first
  admin... it still stays in vault. The private key can be stored encrypted
  by the passkey itself."
- "no other ports should be open no actions accepted until a key is set."
- "we can have dev tests that work keyless".
- A restart needs a manual unlock (gofractally/psibase#2529, Decided).

Where things stand today, on both nodes: the passkey gates the admin login
only (#2395). Block-signing keys are written to `<db>/config` in the clear
(`key = ...`), or live on a PKCS #11 token whose PIN is kept in a
passphrase-encrypted file (C++ only). x-signup keeps provider secrets in
the clear in a node-local table. None of that is a vault.

## 1. What the vault is

One object in the node process. It is the only source of private keys and
secrets for the node itself and for node-local (`x-`) services. A private
key never leaves it: the vault signs. It has three states:

| state | meaning |
|---|---|
| `none` | no vault was ever made on this node (first start) |
| `locked` | there is a vault file; nothing in memory can sign or open |
| `unlocked` | the master key is in memory, since a passkey touch by an enrolled admin |

A node always starts `none` or `locked`. Only a passkey touch unlocks.
Locking, or stopping the node, forgets the master key and every key made
from it.

## 2. From the passkey to the unlock secret (the page's half)

1. The admin passkey is created with the PRF extension (it already is:
   XAdmin `admin-login.ts`). If the authenticator says PRF is not
   available, enrolment fails in words: "this security key cannot unlock
   the node's keys; use another". There is no password fallback.
2. At sign-in the page asks for `prf.eval.first = "psibase node vault v1"`
   and gets 32 bytes, `prf`.
3. The page never sends `prf`. It sends
   `U = HKDF-SHA256(ikm = prf, salt = none, info = "psibase node vault unlock v1")`,
   32 bytes. A logged or leaked request body is then not the passkey's own
   secret, and the same passkey's PRF stays usable for other things with
   other salts.

## 3. The master key and the admins (the node's half)

- The vault has one master key `M`, 32 random bytes, drawn when the vault
  is made (the first admin's first unlock). `M` never leaves the process
  and is never written in the clear.
- Each admin has a sealing key pair made from their `U`:
  `sk = HKDF(U, "psibase node vault admin v1")` as a P-256 scalar, `pk` its
  public key. The vault file keeps, per admin: the passkey's credential id,
  `pk`, and `M` sealed to `pk` (ephemeral P-256 ECDH, HKDF-SHA256,
  AES-256-GCM). Opening needs `sk`, which exists only during a passkey
  touch.
- Unlock by admin A: the node derives `sk` from `U`, opens A's sealed copy,
  holds `M`, forgets `U` and `sk`.
- A second admin B: at B's first sign-in the node records B's `pk`
  ("waiting"). B cannot unlock yet. When an unlocked admin approves B
  (one click on the admin page, while the vault is unlocked), the vault
  seals `M` to B's `pk`. From then on B's touch unlocks. The key itself
  never leaves the vault at any step.
- Removing an admin deletes their sealed copy. `M` does not change.
- If the only admin loses the passkey, `M` is gone and so is everything
  under it: the node gets a new vault and a new identity, registered again.
  The admin page says this plainly and recommends a second admin.

## 4. What is kept in it

Everything is named by a label, `<owner>.<name>`. The owner is `node` or a
node-local service's account name. A service can only name labels that
begin with its own name; the node fixes the caller's identity, the service
cannot claim another.

1. **Derived keys.** A signing key is `HKDF(M, "key" | curve | label | epoch)`
   taken as a scalar of the curve (P-256 or secp256k1). Nothing is stored
   for it but its epoch (a counter, starting at 0, raised to rotate). It is
   the same key after every unlock by any admin.
2. **Derived MAC keys.** `HKDF(M, "mac" | label | epoch)`, 32 bytes.
3. **Imported keys.** A key that exists already (a chain's current
   producer key): stored as AES-256-GCM ciphertext under
   `HKDF(M, "store")`. Imported once, through the admin page.
4. **Secrets** that cannot be derived because somebody else must hold the
   same value (an OAuth client secret, the TURN relay's shared secret):
   stored as ciphertext the same way, set by an admin on the admin page,
   readable only by the service that owns the label.

The node's own labels:

| label | curve | use |
|---|---|---|
| `node.block-signing` | P-256 | the producer's block signatures |
| `node.identity` | P-256 | peering and signed answers (#2529) |

## 5. The vault file

`<db>/vault`, one file, rewritten whole and atomically. It holds: a version;
the admins (credential id, `pk`, sealed `M` or "waiting"); the epochs;
the imported keys and the secrets as ciphertext. Nothing in it can sign or
be read without a passkey touch. It is not chain state, is not synced and
is not in a snapshot. Deleting it is how an operator starts over.

## 6. What the admin page calls

All under the admin session, as the other `/native/admin` endpoints. The
bodies of these requests are never logged.

- `GET /native/admin/vault` →
  `{"state": "none"|"locked"|"unlocked", "since": <time or null>, "by": <credential id or null>, "admins": [{"id": ..., "state": "sealed"|"waiting"}], "keys": [{"label": ..., "curve": ..., "publicKey": <hex>}], "secrets": [{"label": ..., "set": true}]}`.
  Keys and secrets are listed only while unlocked. No private half and no
  secret value is ever in an answer.
- `POST /native/admin/vault/unlock` `{"admin": <credential id>, "secret": <64 hex of U>}`.
  `none`: makes the vault with this admin as its first. `locked` and the
  admin is sealed: unlocks. The admin is unknown: recorded as waiting, and
  the answer says an unlocked admin must approve. A wrong secret is
  refused, counted and slowed like a wrong login.
- `POST /native/admin/vault/lock`.
- `POST /native/admin/vault/admins/approve` `{"admin": ...}` (unlocked only);
  `POST /native/admin/vault/admins/remove` `{"admin": ...}`.
- `POST /native/admin/vault/secrets` `{"label": ..., "value": <hex>}` and
  `.../secrets/remove` (unlocked only).
- `POST /native/admin/vault/import` `{"label": "node.block-signing", "rawData": <hex DER>}`
  (unlocked only).
- `POST /native/admin/vault/rotate` `{"label": ...}` (unlocked only).

The key endpoints the page has today keep their shapes, on the vault:

- `GET /native/admin/keys`: the claims the node can sign blocks with now
  (the `node.block-signing` key, and imported ones): empty while locked.
  The "producer key locked" banner works as it is.
- `POST /native/admin/keys` with no `device`: answers the claim of
  `node.block-signing` (unlocked only). Nothing is written to the config
  file. So a production boot's key step is: sign in, press once, boot with
  the claim.
- `keys/devices` answers `[]`; `keys/unlock` and `keys/lock` (device and
  PIN) are refused: "this node's keys are in its vault".

## 7. What a node-local service calls

Host functions, importable only by node-local services (the `local` scope
of `host-api.json`), none of them a database write, all usable on a request
path. Each answers a small code first so that a service can tell the cases
apart without aborting: 0 ok, 1 the vault is locked (or none), 2 nothing
under this label.

| call | gives |
|---|---|
| `vaultState()` | 0 none, 1 locked, 2 unlocked |
| `vaultPublicKey(label, curve)` | the public key, 33 bytes compressed |
| `vaultSign(label, curve, digest32)` | 64 bytes `r‖s`, low `s` |
| `vaultMac(label, alg, bytes)` | HMAC-SHA256 (alg 0) or HMAC-SHA1 (alg 1) under the label's MAC key, or under the secret stored at the label if there is one |
| `vaultSecret(label)` | the secret's bytes, to the owning service only |

`vaultSecret` is the one call that hands a value out: an OAuth client
secret has to be sent to the provider, so the service that owns it must be
able to read it for the length of a run. Keys have no such call.

While locked, a service says so in words a page can show (x-signup:
sign-up is closed; x-files: 503 for what needs a signature, reads go on).

## 8. Before a key is set

A node whose chain is not booted and whose vault is `none` or `locked`
opens only the admin listener and serves only the setup page: the passkey
sign-in and the boot step. No other listener, no transaction, no peer. The
order of a first start is: sign in (the vault is made), boot with the
vault's block-signing claim as the producer's key, then the listeners
open. A chain is never left with a producer on `auth-any`.

Keyless is a named development mode, `--dev-keyless`: no vault, the old
keyless boot, every listener open. Tests and walks ask for it by name; the
setup page never produces it.

## 9. A locked node after a restart (PROPOSED; question 1)

It syncs, validates and serves what needs no key. It does not produce (its
slots are missed), does not sign answers, and local services answer
"locked" for what needs the vault. The admin page shows it first thing.

## 10. What moves, and what goes

- The producer key: from `key =` in the config file and `--key` to
  `node.block-signing`. A config file with a key in it stops the node with
  one line saying how to import it; the option is gone outside
  `--dev-keyless`.
- The PKCS #11 path and the passphrase-encrypted `secrets` file: gone
  (question 2).
- x-signup's provider secrets: sealed secrets under `x-signup.*`.
- x-files (not landed): `x-files.host` (secp256k1 signing),
  `x-files.nonce` (MAC), `x-files.relay` (a sealed secret used through
  `vaultMac` alg 1).
- The node's identity of #2529: `node.identity`.

## 11. Order of building (Rust first)

1. The vault itself, its file, the admin endpoints, the key endpoints on
   it, the producer signing with it; tests with fixed vectors for every
   derivation, so the C++ node derives the same keys from the same `U`.
2. The host functions for node-local services.
3. Listeners closed until a key is set; `--dev-keyless`.
4. The config-file key path removed.

The admin page's half follows 1; x-signup and x-files follow 2.

## 12. Open questions for the owner

1. A locked node after a restart: serve reads and sync without signing
   (section 9), or close down to the admin page as at first start?
2. PKCS #11 tokens: dropped (your sentence reads so), or kept as a second
   place a key may live?
3. `vaultSecret` hands a typed secret to the service that owns it (it must
   send it to the provider). Acceptable, or must the node make the
   provider call itself?
4. A second admin: approved explicitly by an unlocked admin (proposed), or
   sealed automatically the next time any admin unlocks?
5. An existing chain's producer key in a config file: imported once
   through the admin page (proposed), or must such a node make a new key
   and register it on chain?
