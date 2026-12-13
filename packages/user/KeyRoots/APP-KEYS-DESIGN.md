# App keys: each app's keys from its own private extension of the master

Status 2026-12-13: DESIGN, NOT BUILT. Branch `claude/app-keys`, from `claude/land` at 36d5e00103. This note
replaces the scheme of `packages/user/Chat/KEYS-DESIGN.md` sections 0 and 2 ("key roots": two published roots an
account, every app's key a public child). Nothing is decided here that is the owner's to decide: those points are
marked **NEEDS HIS WORD** and gathered in section 12.

## 1. The model

The owner, 2026-12-13, in his words:

- "The vault should allow apps to request a extended public key or a private public key both should be derived
  from a private extension of the master key..."
- "I think we can have each app publish its own public key, which the vault derives as hash(master + appname +?)
  this form cannot be derived from the public key." / "and this is for decryption only."
- "we can also create a public derivation key for first contact... hash( master + public_encryption ) + extended
  public key from this protects teh master and only risks this one class of data the first ocntact data"
- "Anyone may read the rows (who is signed in).. Users already reveal the apps they use in other ways"

The reading built on them (a READING; the quotes are his):

1. Every app has its own PRIVATE EXTENSION of the master: a hash of the master, the account and the app's name.
   Nothing published says anything about it; nothing an app's keys leak reaches the master or another app.
2. From its extension an app may ask the vault for
   - a PUBLIC KEY under a label, by private derivation: nobody can compute it from anything published. The app
     publishes it. The app's decryption key is this (label `enc`).
   - an EXTENDED PUBLIC KEY under a label: the app publishes it and anyone derives child public keys from it
     (per correspondent, per sequence: a wallet's receiving addresses).
   Each label is a hardened step of its own. Private halves stay in the vault: an app gets operations.
3. ONE account-wide FIRST-CONTACT extended key, for apps the account has never opened (such an app cannot have
   asked for anything): `hash(master, "first contact")`, its extended public key published once an account, a
   public child an app. This is his 12 December form, restricted to first contact.
4. The known weakness of public derivation (an extended public key plus one child private key gives that extended
   key's private key) now costs, at most, the children of that ONE extended key: first-contact data for the
   first-contact key; one label's children for an app's own. Never the master, an extension, or another label.

So three things an account has: hash-derived per-app keys (public half published per app at first use;
decryption only); the first-contact extended public key (published once); and whatever signs (section 8, open).

### The vault's interface (a client plugin's host calls; the app is the broker's stamp, never an argument)

| Call | Answers |
|---|---|
| `app_pub(label)` | the 33-byte public key of this app's plain key under `label` |
| `app_xpub(label)` | the 65-byte extended public key of this app's extended key under `label` |
| `app_publish(kind, label)` | makes sure that key's row is on the chain (section 6); answers the key and its version |
| `app_decap(key, expected, items[{eph, context}])` | each box's 32-byte secret. `key`: this app's plain key under a label, a child of this app's extended key under a label, or this app's first-contact child |
| `app_secret(context)` | 32 bytes of the app's own (a store key), from its extension |
| `app_sign(...)` | OPEN: section 8 |

### The rows (service `key-roots`; written by the account alone; read by any signed-in account)

| Table | Key | Holds | Written |
|---|---|---|---|
| `Account` | account | version, suite, the first-contact extended public key (65 bytes) [, the statement key: section 8], set_at | once, by the platform, at the first page of a signed-in account |
| `AppKey` | (account, app, label) | kind (plain 33 / extended 65), version, the key, set_at | at the app's first use by that account, when its plugin asks |
| `AccountHistory`, `AppKeyHistory` | (…, version) | what was replaced, and when | at a change |

## 2. Derivation, exactly

The tree's own pattern, from `packages/user/Vault/ui/src/derive.ts` and `passkey/account-keys.ts`:

```
H(purpose, fields…)   = SHA-256( u32le(2) || u8(purpose) || chainId[32] || fields… )                account-keys.ts
K(key, kind, fields…) = HMAC-SHA-256( key, u32le(1) || u8(kind) || chainId[32] || account u64le || fields… )  derive.ts
root  = H(1, passkey PRF output)       owner = scalar(H(3, root, account, ownerSeq))     active = scalar(H(4, owner, …))
P     = H(8, root, account)            the vault secret from the passkey; V of every vault made since 2026-12-10
```

New, all under `K` (so the suite number, the network and the ACCOUNT are in every step: two accounts on one passkey
never share a key). Kinds 1 to 7 are derive.ts's; 8 and 9 were the two roots and are retired, never reused.

```
M        = K(P, 10, u32le(generation))                         THE APP-KEYS MASTER, 32 bytes. "master" in this note.
E_app    = K(M, 11, app u64le)                                 the app's PRIVATE EXTENSION
plain    = scalar( K(E_app, 12, app u64le, u8(len) || label, u8(counter)) )           P_label = d*G, 33 bytes
extended : seed = K(E_app, 13, app u64le, u8(len) || label, u8(counter))
           I = HMAC-SHA-512( key = "psibase/app-xkey/v1", seed );  d = I[0..32], c = I[32..64]   XPUB = serP(d*G) || c, 65 bytes
first contact : seed = K(M, 14, u8(counter));  I = HMAC-SHA-512( key = "psibase/first-contact/v1", seed )   same form
secret   = HKDF-SHA-256( salt = chainId, ikm = E_app,
                         info = "psibase/vault/app-secret/v1" || account u64le || app u64le || u16le(len) || context )
[statement key = scalar( K(M, 15, u8(counter)) )               only under section 8's option (a2)]
```

- `scalar()` and the counter are account-keys.ts's: the 32 bytes as a big-endian number, the counter from 0 until
  `1 <= d < n`. Curve: secp256k1. Public keys: compressed SEC1, 33 bytes. Extended public key: 65 bytes as today.
- `app` is the app's account NUMBER (`psibase::AccountNumber`), not its text. `label`: 1 to 32 bytes of
  `[a-z0-9][a-z0-9._-]*`, chosen by the app, meaningful only under ITS extension.
- A CHILD of an extended key: BIP32 CKDpub / CKDpriv, non-hardened, exactly the code that exists
  (`ckd_pub`, `ckd_priv`, and the three-step path of a 64-bit selector, 22 + 21 + 21 bits: today's `app_path`).
  The selector is any u64 but 0. For the first-contact key the selector is the app's account number.
- `generation`: 0. It is in the MASTER's step, not in each key's, so that a later change of the account's keys
  gives a master that the old one does not lead to. NO BOX CARRIES A GENERATION: a reader tries the keys it keeps,
  newest first. Raising it (and the old master sealed under a new passkey) is not built here. **NEEDS HIS WORD**
  (section 12, 3).
- Sealing is unchanged: the KEM (`psibase/vault/app-kem/v1`: ECDH, HKDF with the network, account, app, both keys
  and the context), the box (`eph[33] || AES-256-GCM`), the suite name. The chain's `suite` becomes 2.
- From P and never from a V that is not P, as the roots today: where P is not in the vault yet, `locked` with
  `passkey: true`.

**Vectors.** One file read by both languages, as today: `rust/psibase_app_keys/vectors/app-keys.json` (replaces
`cross.json`; written by the vault's test with a switch, read by `tests/vectors.rs`): for fixed P, network,
account, generation: M; for two apps: E_app, a plain key (private and public), an extended key, three children,
the secret; the first-contact key and its child for both apps; a KEM secret and a box for each kind of key;
a signature. `bip32.json` stays (CKD is still BIP32's).

## 3. What "master" is, and what the terminal holds

- The passkey's PRF output and `root` exist only while the passkey's prompt is up. `owner` and `active` come from
  `root`. They are NOT the master of this note and nothing here leads to them.
- `P` is the vault's secret. It also makes every app's `V_S` (wallet seeds in a vault whose V is P), the settings
  keys and the vault's state key. It is NOT handed to a terminal.
- **`M` is the master**: one hardened step from P, of its own kind. From M: every app's extension, so every app's
  plain keys, extended keys, children and secrets; the first-contact key; (a2) the statement key. NOT from M: P,
  `root`, the passkey's secret, the owner key, the active key, any `V_S`, any settings key.

**The terminal** (his words: it "may get the two active and encryption roots... it can act the same as home
without a login to browser per level"; in memory only; nothing on disk). Reading: the "encryption root" is M; the
"active root" is the account's active key, which a terminal is already handed. So at the web-login hand-off the
record carries `master` (M, 32 bytes, and its generation) where it carries `roots: {enc, sig}` today, sealed with
HPKE to the terminal's one-time key as now. clpsi's vault process holds M IN ITS MEMORY ONLY (as it holds the
roots today: `rust/psibase_vault/src/roots.rs`), derives per app, per call, for the app the broker stamps, and
has no method that gives M, an extension or a private key out. A terminal therefore acts for every app like Home.
What reads that process's memory has the account's keys in every app, as today. EXPORT IS ALWAYS MASTER-LEVEL
MATERIAL: nothing exports one app's extension. **NEEDS HIS WORD** (section 12, 1): that M, not P and not two
public-derivation roots, is what "the two roots" become.

(Outside this change: the terminal keeps the active key in a file under a passphrase, as on head.)

## 4. Who may ask what, and the bounds

Unchanged: only a PLUGIN asks (`broker.rs` `app_key_call`: `call.kind != Kind::Plugin` is refused); the app is the
broker's record of whose module sent the request; the account is the host's user; the vault's frame answers `ks/*`
to Supervisor's `host` only; no answer is a private key, an extension or M.

- `app_decap`: 1 to 256 items; a context of 1 to 256 bytes; `expected` empty or 33 bytes (the key the caller read
  from the chain: another passkey answers `other-passkey`). New: `key`, one of `plain(label)`,
  `child(label, selector)`, `first-contact` (no argument: the child is the stamped app's).
- Labels: the form above; at most 32 distinct labels an app a session (the broker counts); at most 8 PUBLISHED
  labels an account an app (the service refuses a ninth).
- THE RULE THAT STAYS: a child private key under a published extended key never leaves the vault or the terminal's
  vault process. It no longer guards everything: it guards that extended key's children.
- A plain key's private half does not leave either (the owner, 2026-12-10: all decryption is done in the vault).
  If one leaked it would cost that key only; that is the point of the change.

## 5. First contact

A writes to B in app X.

1. A's plugin asks the directory `keysOf([B], X, "enc")` (one query). It answers, an account: B's `AppKey` row
   if there is one, and B's first-contact extended public key if B has an `Account` row.
2. Row: seal to it. No row, but a first-contact key: A derives `child = CKDpub(first-contact, X's number)` and
   seals to that, with the same KEM and box, scope `(network, B, X)`. Neither: B has not signed in since this
   shipped; the app holds the message as today ("no-roots").
3. THE BOX HAS NO TAG of which key it was sealed to and no generation. The receiver tries: its own keys newest
   first, then first contact (two `app_decap` calls only where both kinds wait). An app may say the kind in its
   own envelope; the platform does not need it.
4. WHICH APP MAY OPEN IT: the vault derives the first-contact child for the app the broker stamped and no other,
   and the app's number is also in the KEM's info. App Y's plugin asking gets Y's child and a secret that opens
   nothing of X's. The separation is in the key itself and in the header binding, both; the second costs nothing.
5. B opens X for the first time: X's plugin calls `app_publish(plain, "enc")` (B's row appears), then opens what
   waits, first-contact boxes with `key = first-contact`. What it read it keeps in its own device store, as Chat
   and Mail keep every message. NOTHING IS RE-SEALED on the chain or in a mailbox: an old first-contact box stays
   readable by B's vault (and B's other devices) through the same child.
6. A learns of B's row the next time it asks the directory, which it does before a send to a key it holds only as
   first-contact, and when anything arrives from B. A pin moves first-contact -> app key and NEVER BACK: once A
   has seen B's row for X, A does not seal to B's first-contact child again (a directory that stops showing the
   row is refused, as a lower version is today). There is nothing to re-key: each message is sealed for itself.
7. B's app accepts first-contact boxes for as long as it likes: only B's vault opens them.

What it costs, said plainly: one first-contact child private key together with the published extended key gives
the first-contact private key, and with it every first-contact box of every app of that account. Nothing else:
not an app's own key, not M.

## 6. The rows, the writer, the reader

Service `key-roots` (the name stays: it still holds roots; **cheap to rename**, section 12, 6). Rust, written to
`doc/consensus/host-api.md` (the typed `call`, `kvGet` with a destination, `kvPut` insert-only for a first row)
and formatted with plain `cargo fmt` (the tree has no rustfmt.toml).

```
Account         { account, version, suite, first_contact: [65] [, statement: [33]], set_at }       pk account
AppKey          { account, app, label, kind: 1 plain | 2 extended, version, key, set_at }        pk (account, app, label)
AccountHistory  pk (account, version)      AppKeyHistory  pk (account, app, label, version)     + replaced_at
setAccount(expectVersion, suite, firstContact [, statement])
setAppKey(app, label, kind, expectVersion, key)
```

- WHO MAY WRITE: the account, `get_sender()`, in a transaction it signs. No sponsor path. Every key is checked to
  be a point of the curve; lengths, label form, the bound of 8 labels; `expectVersion` as today.
- WHO SENDS IT: the platform, asking nobody, from the vault's own answer; `key-roots` stays on the denylist of
  `Supervisor/ui/src/host/consent.ts`, so no page or plugin can have either action signed.
  - `Account`: as the roots are published today (`host/publish-roots.ts`, the `/host.html` frame of any page of a
    signed-in account whose vault can answer): the first page after sign-up, or the first sign-in since.
    Creation only (`expectVersion` 0).
  - `AppKey`: when the app's plugin calls `app_publish`: Supervisor asks the vault for that key of the STAMPED
    app, reads the row, and where there is none sends ONE transaction with ONE action, built from the stamp and
    the vault's answer; no byte of it is the plugin's. Creation only. In a terminal clpsi does the same with the
    active key it holds.
  - COST: one transaction an account an app (an app that publishes two labels at once: one transaction, two
    actions), PAID FROM THE ACCOUNT'S FUEL, with no question. Today it is one an account. **NEEDS HIS WORD**
    (section 12, 5).
- Sealing to ONESELF needs no row: `app_pub` answers the key and the plugin seals to it (Files' file keys).
- QUERIES (pql only): `account(account)`, `keysOf(accounts <= 64, app, label)`, `keyAt(account, app, label,
  version)`. Each entry has a `state`: `key`, `first-contact` (no row for this app), `no-keys`, `no-account`.
  There is no query that lists an account's apps.
- "READABLE BY ANYONE SIGNED IN" IS ENFORCEABLE ON HEAD AS IT IS, and the present query service does it
  (`query-service/src/lib.rs:141-152`): `serveSys(request, socket, user: Option<AccountNumber>)` is given the
  session's account by http-server; a request with no session, on another host, or made through another app
  (`X-Psibase-Via`) is nobody's and every query answers `permission denied`. Nothing is missing. What the gate is
  NOT: the rows are chain state, so whoever runs a node reads them without asking; node-local services do
  (x-files reads the table directly).

## 7. What is kept, renamed, added, removed (against claude/land)

KEPT as it is: `ckd_pub`, `ckd_priv`, `Xpub`/`Xprv`, the 64-bit path, both "no key" cases; `encapsulate`,
`decapsulate`, `box_seal`, `box_open`, `seal_to`, `split_sealed`; `signed_digest`, `sign_for`, `verify_for`; the
broker's stamping and bounds (`app_key_call`, `app_request_fault`); Supervisor `host/app-keys.ts` and the
worker-to-frame door; the vault's `answer.ts` rule; the service's `set`/version/history skeleton and its query
gate; the publication machinery (`publish-roots.ts`: read, compare, create only, remember); the hand-off's
sealing; the terminal's in-memory-only holder; the failure kinds; KeyNotes; `bip32.json`; the "WHAT IT COSTS"
test (now about the first-contact key).

RENAMED / RE-PURPOSED: the `enc` root -> the first-contact key (same construction, from M, kind 14);
`app_public(root, app)` -> `child_public(xpub, selector)`; `Roots` row -> `Account`; `roots`/`rootsOf` ->
`account`/`keysOf`; `ks/roots` -> `ks/account-keys`; `ks/app-public` -> `ks/child-public`; `key-roots.ts` ->
`app-keys.ts`; `publish-roots*.ts` -> `publish-keys*.ts`; `roots.rs` -> `master.rs`; `HandedRoots` ->
the handed master; `cross.json` -> `app-keys.json`.

ADDED: M, the extension, plain and labelled extended keys; `AppKey` and its history, `setAppKey`; `app_pub`,
`app_xpub`, `app_publish`, the `key` of `app_decap`; `app_secret` (it is NOT on claude/land: it is on claude/chat,
from the `enc` root; here it comes from the extension, with claude/chat's call shape less `expected`); per-app
publication in Supervisor and clpsi; the label bounds.

REMOVED: the `sig` root and every per-app signing key by public derivation; the per-app ENCRYPTION key as a public
child of an account root; `root_private` kinds 8 and 9; `sig_root`; the hand-off's `roots: {enc, sig}`. No
compatibility path, no second derivation, no migration: chains are re-created.

## 8. SIGNING: laid out for the owner, not decided

What `app_sign` is today: ECDSA under the account's per-app child of the `sig` root, over
`SHA-256("psibase/vault/app-sign/v1" || chainId || account || app || u16le(len) || context || digest)`. The vault
builds that wrapper; the app is the broker's stamp; the caller supplies a context label and a 32-byte digest. It
never signs bare caller bytes. A verifier computes the signer's key from the signer's published `sig` root.

### Every caller

Plumbing on claude/land (not callers of their own): `rust/psibase_client_plugin/src/host.rs:306, 396`;
`rust/psibase_broker/src/broker.rs:2037-2068`; `packages/user/Supervisor/ui/src/host/host.ts:941-946`,
`host/app-keys.ts`; `packages/user/Vault/ui/src/keystore.ts:512-531`, `session.ts:292`;
`rust/clpsi/src/appkeys.rs`, `vaultd.rs:243`; `rust/psibase_vault/src/roots.rs:130`.

| Branch, file:line | What is signed (context; digest of) | Who verifies, with what key |
|---|---|---|
| land `KeyNotes/plugin-core/src/lib.rs:253` | a text (`SIGNED`; SHA-256 of it) | the same plugin's `verify` (`:257`), any account's: the signer's child of its `sig` root from the directory. A demonstration |
| chat `Chat/client-plugin/src/keyring.rs:84` | THE ONE DOOR of Chat (`sign_all`); its callers follow | |
| chat `engine.rs:1967` | every MESSAGE sent: the sealed envelope (`chat/…/mail`; `psibase chat/2/sealed`), one signature a variant | each recipient's plugin, before its vault is asked to open (`core/src/keys.rs:142`), under the key it PINNED from `key-roots.rootsOf` (`engine.rs:294`) |
| chat `engine.rs:2534` | read/delivery receipts, a batch a call | the same |
| chat `engine.rs:1754` | a group operation (`psibase chat/2/op`) | every member's plugin, pinned key |
| chat `engine.rs:2004`, `:2057` | a knock and a welcome, in the clear (`…/knock`, `…/welcome`) | the other side's plugin, the signer's key at the version named, read from the chain (`engine.rs:2022, 2045, 2068`) |
| chat `calls.rs:272` | each call signal (offer, answer, candidates…): a sealed envelope | the peer's plugin, pinned key |
| chat `direct.rs:326`, `:769`, `:835` | a direct channel's introduction, hello (binds both DTLS fingerprints) and proof | the peer's plugin, pinned key |
| chat `core/src/clear.rs:117-133` | a room line: made and verified in core; no caller on claude/chat signs one yet | |
| mail `Mail/client-plugin/src/keys.rs:110` | THE ONE DOOR of Mail; callers: `engine.rs:581` (every mail, batched), `direct.rs:270` (introduction), `:549` (hello), `:604` (proof) | the recipient's plugin (`keys.rs:54-56`), the signer's child from the directory |
| hosts `packages/local/XFiles/client/src/lib.rs:194` | a SESSION STATEMENT `{host, domain, account, app, expires_ms, host_nonce}` (`x-files.Session.v1`) | THE NODE: `XFiles/service/src/lib.rs:952` -> `wire/src/lib.rs:1032`. Its key: `app_sig_key` (`service/src/lib.rs:521-531`) reads `key-roots`' row STRAIGHT FROM CHAIN STATE and derives the child for the session's app |
| hosts `XFiles/client/src/lib.rs:221` | a ROOT UPDATE `{account, app, host, domain, root, sequence, bytes, files, time_ms, previous}` (`x-files.Root.v1`) | the node (`service/src/lib.rs:1506` -> `wire:1063`) and the account's own devices reading it back (`wire:1093`) |
| hosts worktree, uncommitted | permit and drop orders (`x-files.Permit.v1`, `x-files.Drop.v1`) | the node, the same key |

No service on any chain verifies one of these in a transaction: every verifier is a client plugin or the
node-local x-files. Chat's and Mail's services check no signature.

### The options

**(a) No per-app signing key.** The vault signs the statement it builds (the wrapper above, the app's name inside
by the stamp) with ONE key of the account. Two variants:
- (a1) the account's ACTIVE key. Nothing to publish; a verifier reads auth-sig. But one key then signs transactions
  and statements; it changes for reasons of control ("sign out other devices"), after which x-files' stored roots
  and every pinned Chat key stop verifying; and auth-sig keeps no history. KEYS-DESIGN 2.7 (A0) set this aside for
  those reasons.
- (a2) a STATEMENT KEY of its own: `scalar(K(M, 15))`, its public half in the `Account` row beside the
  first-contact key (the same one transaction), versioned with history.

**(b) A per-app signing key**: a plain key under the app's extension (label `sig`), its row beside `enc`.

| Caller | under (a2) | under (b) |
|---|---|---|
| Chat, Mail (every call above) | NO CHANGE to a call or to what is signed. The pinned `sign` key is the account's statement key (one an account, any app) | no change to a call. The pinned `sign` key is the signer's `(account, app, "sig")` row; the app publishes two labels at first use |
| x-files session and root | `app_sig_key` reads `Account.statement` from chain state; no derivation. Works for an app's first session with no per-app row | `app_sig_key` reads the `AppKey` row `(account, app, "sig")`: THE ROW MUST BE ON CHAIN BEFORE THE APP'S FIRST SESSION (a transaction and its block before Files answers; the client has a "no keys yet" state for it) |
| KeyNotes | verify reads the account row | verify reads the app row |
| a leak costs | the account's statements in every app. No decryption, no transaction | that app's statements only |
| rows | none more | one more an account an app; reveals nothing `enc` does not |

**Message rate.** Chat signs every message, and already makes a vault round trip for each (one `app_sign`, batched
where there are several): plugin -> broker -> Supervisor's worker -> its frame -> the vault's frame, where today
the root is made from P, three CKDpriv steps and (for `expected`) three CKDpub steps are done, then one signature,
one verification of it in the vault and one more in the plugin (`keyring.rs:91`). No timing of it is recorded in
the tree, and none was taken for this note. Under either option the round trip stays (a private key does not
leave the vault) and gets cheaper: three HMACs and one point multiplication in place of the six CKD steps. Bursts (a call's candidates,
receipts) are batched or few. If a measurement shows it is too slow, the cure is a third form, not taken here:
the vault signs once a short-lived key the plugin holds, and messages carry that certificate (97 bytes each).

**Recommendation: (a2).** His words make the per-app key "for decryption only". A signer is present by
definition, so per-app signing keys buy isolation only for a key that never leaves the vault, at the price of a
second row an app and of x-files waiting for a block before an app's first session. (a2) changes no caller, keeps
one row an account, keeps signing apart from the transaction key and versioned. What (a2) gives up: one app's
statements cannot be revoked apart from another's. If he reads "the two active and encryption roots" as "the
active key signs", that is (a1), with the costs listed. Under his newest model the same question is: MAY AN APP
ASK FOR SIGNATURES UNDER KEYS OF ITS OWN EXTENSION? (b) is "yes, on plain keys". A wallet that spends from its
receiving addresses would need "yes, on children too, over digests the vault does not wrap": a larger door, not
proposed here. **NEEDS HIS WORD** (section 12, 2).

## 9. What changes for each consumer

- **Vault** (`ui/src`): `key-roots.ts` -> `app-keys.ts` (section 2); `session.ts` `withRoot`/`withAppKey` ->
  `withMaster`/`withExtension`; `keystore.ts`: `ks/account-keys`, `ks/app-pub`, `ks/app-xpub`, `ks/app-decap`
  (+ `key`), `ks/app-secret`, `ks/child-public`, `ks/app-sign` as ruled; `cli-login/terminal-roots.ts` hands M.
  The grant is untouched.
- **Supervisor**: `host/app-keys.ts` (the new methods), `host/host.ts:941`, `publish-roots*.ts` -> the account row
  and the per-app row; `consent.ts` unchanged.
- **Broker / plugin runtime**: the new method names, `AppKeyCall` gains the operation, the key and the label; the
  label bounds; items and contexts as they are.
- **clpsi / psibase_vault**: `roots.rs` -> `master.rs` (M in memory; `Use` gains the key); `vaultd.rs`
  `import_roots` -> `import_master`; `appkeys.rs`; `signin.rs`/`handoff.rs` (the record's member); per-app
  publication signed with the active key.
- **KeyRoots**: section 6; `client-plugin/api`: `Entry::keys(app)` answers the app's key OR the first-contact
  child, saying which.
- **KeyNotes**: `plugin-core` publishes at first use, opens both kinds; `notes-x` gets the first-contact walk.
- **Chat** (claude/chat, rebased by its owner): `PinnedKey` = `(account, kind, version, enc, sign)` from `keysOf`;
  `keyring.rs` passes `key`; `app_publish` when Chat opens; a first-contact pin is asked again before a send;
  the "held, and knock" path stays for an account with no `Account` row. Its own `app_secret` plumbing goes
  (this branch has it).
- **Mail** (claude/mail): the same, all behind `client-plugin/src/keys.rs` (`directory`, `decap`, `sign`,
  `store_key`).
- **Files / x-files** (claude/hosts): `own_keys` -> `app_pub("enc")`, no row needed to seal to oneself;
  `service/src/lib.rs:521-531` per section 8; `tests.rs:103`.
- **STAYS**: the shape of `app_decap` (`expected`, items of `eph` and `context`, a 32-byte secret each), the box,
  the KEM; `app_secret(context)` -> 32 bytes; who names the app; "nobody is asked"; the terminal's memory-only
  rule; the failure kinds.

## 10. Order of commits (each verified, each builds)

1. This note.
2. `rust/psibase_app_keys`: the new derivations beside the old; `app-keys.json`; unit tests.
3. Vault: `app-keys.ts`, the same vectors; `session.ts`, `keystore.ts`; tests.
4. `key-roots` service, queries, client api; chain tests.
5. Plugin runtime and broker: calls and bounds; tests.
6. Supervisor: the calls, both publications; tests.
7. Terminal: `psibase_vault`, clpsi, the hand-off; tests.
8. KeyNotes and the walks.
9. THE OLD DERIVATION REMOVED from both libraries (until here it exists beside the new one inside the branch
   only, so that each commit builds; the branch's tip has one way), READMEs, `client-plugins.md`, a pointer in
   KEYS-DESIGN.md, the write-up.

## 11. Tests, and the write-up

- Unit, both languages on one file: every line of section 2; two accounts on one P differ; two apps differ; two
  labels differ; a plain key is not computable from any published value (no function takes public input to it);
  WHAT IT COSTS: a first-contact child plus the published key gives the first-contact key AND NOTHING of an app's
  own key or M; the same for a labelled extended key.
- Vault operations: another app's stamp opens nothing; first-contact child of X does not open Y's box; another
  passkey; locked; not the host; never a private key in an answer.
- Chain (psitest): only the account writes either row; versions; history; bad points; the ninth label; the
  queries refuse a request with no session, another host, `X-Psibase-Via`.
- Broker/runtime: only a plugin; label form; the 33rd label; items and contexts.
- Supervisor: `app_publish` sends exactly one action for the stamped app, creates only, never over another row.
- Walks (headless Chromium, scratch chain): the Key notes walk (two apps, two accounts, a second device); FIRST
  CONTACT: A writes to B who never opened `notes-x`, B opens it, reads, B's row appears, A's next note is sealed
  to the row; the terminal walk.

The write-up for the owner must say: BEFORE: two published roots, any account's key in any app computable by
anybody, one leaked app key plus the root = every app. AFTER: a hashed key an app, published at first use; one
first-contact key an account; (signing as ruled). WHAT AN OBSERVER LEARNS: a signed-in account that asks about
(account, app) learns whether that account has used that app and since when; node operators read all rows.
WHAT A LEAKED KEY COSTS: an app's key, that app (that label); a first-contact child, all first-contact data of
the account and nothing else; M (a terminal's memory, the vault), every app. What it does not give: forward
secrecy; a second passkey still makes other keys; an account that never signed in cannot be written to.

## 12. For the owner's word

1. **The master and the terminal**: M (a step of P for app keys alone) is "the master"; the terminal holds M in
   memory and the active key, not P and not the passkey's secret.
2. **Signing**: (a1), (a2) or (b). Recommended (a2).
3. **Generation**: in the master's step; 0; raising it is not built.
4. **First contact account-wide, and apps' own keys of either kind beside it**: the reading of section 1.
5. **Per-app publication with no question, paid from the account's fuel**, bounded at 8 labels an app.
6. The service keeps the name `key-roots`.
7. The sign-in gate is on the query; the rows are chain state.
8. A follow-up this makes possible, NOT in this change: in a browser that keeps the vault's storage apart, an
   app's grant could now carry that app's extension (one app's keys and nothing else), which would end
   `vault-apart` for an app's own keys. It is material of one app leaving the vault's own page's storage for its
   frame's: his to allow.
