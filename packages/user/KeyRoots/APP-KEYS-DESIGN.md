# App keys: each app's keys from its own private extension of the master

Status 2026-12-13: PARTLY BUILT on `claude/app-keys` (from `claude/land` at 36d5e00103): the derivation in both
languages and the vault's operations (section 13 says what). This note replaces the scheme of
`packages/user/Chat/KEYS-DESIGN.md` sections 0 and 2 ("key roots": two published roots an account, every app's
key a public child). Reviewed at d49d89a2f0 (`~/agents/app/notes/app-keys-design-review.md`); this text has that
review's changes. What is the owner's to decide is marked **WAITS** with the number of his question in section 12,
and NOTHING THAT WAITS IS BUILT.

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
   - a PUBLIC KEY, by private derivation: nobody can compute it from anything published. The app's decryption key.
   - an EXTENDED PUBLIC KEY: the app publishes it and anyone derives child public keys from it.
   Private halves stay in the vault: an app gets operations.
3. ONE account-wide FIRST-CONTACT extended key, for apps the account has never opened (such an app cannot have
   asked for anything): `hash(master, "first contact")`, its extended public key published once an account, a
   public child an app. This is his 12 December form, restricted to first contact.
4. The known weakness of public derivation (an extended public key plus one child private key gives that extended
   key's private key) now costs, at most, the children of that ONE extended key. Never the master, an extension,
   or another key.

### What is his and what is the authors'

His: the four quotes, and so: a private extension an app; a published per-app key for decryption only; an extended
public key an app may ask for; the account-wide first-contact extended key; rows read by the signed-in.

THE AUTHORS' FILLING, not his words:
- LABELS. His formula is `hash(master + appname + ?)`; a label (so that an app can have more than one key) is our
  filling of "?", and "each label a step of its own" follows from it. The number 32 (labels a session, bytes a
  label) is ours. HIS (2026-12-13, to the peer): "key rows should be limited to one per app... why do they need
  more?" So a label is an input of DERIVATION inside the vault and never part of a row.
- AN APP'S OWN EXTENDED KEY put to a use ("a wallet's receiving addresses"): his sentence covers asking for one;
  no use of one is his.
- `app_secret` (a lasting symmetric secret handed to a plugin): nothing of his covers it. **WAITS** (4).
- The terminal's "encryption root" read as M, and its "active root" as the account's active key. DECIDED BY THE
  COORDINATOR AND BUILT (section 3, "M handed to the terminal"); P instead is the owner's to choose (5).
- Tables, versions, the queries' names, the service's name.

### The vault's interface (a client plugin's host calls; the app is the broker's stamp, never an argument)

| Call | Answers | State |
|---|---|---|
| `app_pub(label)` | the 33-byte public key of this app's plain key under `label` | built in the vault |
| `app_xpub(label)` | the 65-byte extended public key of this app's extended key under `label` | built in the vault |
| `app_decap(key, expected, items[{eph, context}])` | each box's 32-byte secret. `key`: this app's plain key under a label, a child of this app's extended key under a label, or this app's first-contact child | built in the vault |
| `app_publish(kind)` | QUEUES the app's ONE row, its key of that kind under the label `enc`: it rides the person's next transaction from this app's own page (section 6A). Answers `published`, `pending`, `other-passkey`, `full` or `no-vault`, at once | ruled (1); to build in milestone 3 |
| `app_secret(context)` | 32 bytes of the app's own | **WAITS** (4): no operation answers it |
| `app_sign(...)` | as on claude/land, untouched | **WAITS** (2): section 8 |

### The rows (service `key-roots`; written by the account alone; read by any signed-in account)

| Table | Key | Holds |
|---|---|---|
| `Account` | account | version, suite, the first-contact extended public key (65 bytes) |
| `AppKey` | (account, app): ONE ROW AN APP | kind, and the key (kind 1 plain: 33 bytes; kind 2 extended: 65) |

No history table, no time of setting, no query by version for these rows: nothing reads them (a replaced
ENCRYPTION key is used by nobody again: senders seal to the present one, the receiver's vault derives the old
private key itself, a box carries no version). `set_at` would tell every signed-in account WHEN a person first
used an app, for no reader. The two key roots' own row and history (`Roots`, `History`) stay as they are until
signing is ruled.

## 2. Derivation, exactly

The tree's own pattern, from `packages/user/Vault/ui/src/derive.ts` and `passkey/account-keys.ts`:

```
H(purpose, fields…)   = SHA-512( u32le(3) || u8(purpose) || chainId[32] || fields… )   64 bytes     account-keys.ts (suite 3, #2554)
K(key, kind, fields…) = HMAC-SHA-256( key, u32le(1) || u8(kind) || chainId[32] || account u64le || fields… )  derive.ts
root  = H(1, the passkey's two PRF outputs[64])    owner seed = H(3, root, account, ownerSeq)    active seed = H(4, owner seed, …)
P     = H(8, root, account)[0..32]     the vault secret from the passkey; V of every vault made since 2026-12-10
```

(Since suite 3 the root and the account's seeds are 64 bytes. P IS THE LEADING 32 BYTES of its hash, and everything
below starts from P exactly as before: `K` is still HMAC-SHA-256 with 32-byte keys, and nothing below changed
form. The account's own keys no longer use `scalar()`: `passkey/signer-rules.ts`.)

New, all under `K` (so K's suite number `u32le(1)`, the network and the ACCOUNT are in every step: two accounts on
one passkey never share a key). Kinds 1 to 7 are derive.ts's; 8 and 9 are the two roots'.

```
M        = K(P, 10, u32le(0))                                  THE APP-KEYS MASTER, 32 bytes. "master" in this note.
E_app    = K(M, 11, app u64le)                                 the app's PRIVATE EXTENSION
plain    = scalar( K(E_app, 12, app u64le, u8(len) || label, u8(counter)) )           P_label = d*G, 33 bytes
extended : seed = K(E_app, 13, app u64le, u8(len) || label, u8(counter))
           I = HMAC-SHA-512( key = "psibase/app-xkey/v1", seed );  d = I[0..32], c = I[32..64]   XPUB = serP(d*G) || c, 65 bytes
first contact : seed = K(M, 14, u8(counter));  I = HMAC-SHA-512( key = "psibase/first-contact/v1", seed )   same form
```

- `scalar()` and the counter (key-roots.ts; account-keys.ts had them under suite 2): the 32 bytes as a big-endian number, the counter from 0 until
  `1 <= d < n` (rejection, not reduction). Curve: secp256k1. Public keys: compressed SEC1, 33 bytes.
- `app` is the app's account NUMBER (`psibase::AccountNumber`), not its text. `label`: 1 to 32 bytes of
  `[a-z0-9][a-z0-9._-]*`, chosen by the app, meaningful only under ITS extension.
- A LABEL AND ITS KIND. The plain key and the extended key under one label are two unrelated keys (kinds 12 and
  13). An app PUBLISHES one key: its key under the label `enc`, of the ONE kind it chooses (section 6). Every
  other label is a purpose inside the vault: its keys are used (`app_pub`, `app_xpub`, `app_decap`) and handed
  to whom the app likes, and have no row.
- A CHILD of an extended key: BIP32 CKDpub / CKDpriv, non-hardened, exactly the code that exists, and the
  three-step path of a 64-bit selector (22 + 21 + 21 bits). The selector is any u64 but 0. For the first-contact
  key the selector is the app's account number. An app's own extended keys and the first-contact key are DIFFERENT
  PARENTS: a selector that equals an app's number means nothing under an app's own extended key.
- THE 4 BYTES AFTER THE KIND IN M's STEP ARE ZERO, and that is all there is of a "generation" in what is built:
  no row, no hand-off, no box and no call carries one. They are there so that a later master can be one this one
  does not lead to. What that needs is NOT SPECIFIED HERE and nothing may guess it: where a device learns the
  number, who tries older masters and how many, what a terminal holds after a change. **WAITS** (7). Said so the
  ruling has the facts: with the SAME passkey every such master is recomputed from P, so a new number protects
  against a master that leaked (a terminal's memory), not against whoever has P.
- A PASSKEY CHANGE gives another P and so another M with no number involved; the old M is reachable only from the
  old P. P also makes every wallet seed (`K(P, 4, service)`) and every settings key, which M does not. What the
  kept blob holds (the old M: sealed messages open, wallets and settings need their own backup; or the old P:
  everything opens and the blob is worth the wallets) is **WAITS** (3). Nothing of it is built.
- THE SUITE a row names is `psibase_app_keys::APP_KEYS_SUITE` = 2 (the two roots' rows keep `SUITE` = 1). K's
  prefix (`VAULT_SUITE`, `u32le(1)`) does not move. (The account keys' own suite, account-keys.ts `SUITE`, is 3 since
  #2554; no row names it.)
- Sealing is unchanged: the KEM (`psibase/vault/app-kem/v1`: ECDH on a checked point, HKDF with the network,
  account, app, both public keys and the context), the box (`eph[33] || AES-256-GCM`).
- From P and never from a V that is not P, as the roots today: where P is not in the vault yet, `locked` with
  `passkey: true`.
- `app_secret` **WAITS** (4). The library has one function for it (`Extension::secret` / `appSecret`: HKDF-SHA-256
  with salt = chainId, ikm = E_app, info = `"psibase/vault/app-secret/v1" || account || app || u16le(len) ||
  context`, context 1 to 256 bytes) that NO OPERATION REACHES. If he allows it, it should first take a step of
  its own, `S_app = K(E_app, 16, app u64le)` as HKDF's input, so that the extension is used by one construction
  only (the review's H4); that changes its vectors and nothing else.

**Vectors.** `rust/psibase_app_keys/vectors/app-keys.json`, written by the vault's test with a switch and made
again byte for byte by `tests/app_keys.rs`: for fixed P, network, account: M; the first-contact key; for each of
five apps: the extension, the first-contact child, and under two labels a plain key, an extended key and two
children, each with a KEM secret and a sealed box. `cross.json` and `bip32.json` stay.

## 3. What "master" is, and what the terminal holds

- The passkey's PRF output and `root` exist only while the passkey's prompt is up. `owner` and `active` come from
  `root`. They are NOT the master of this note and nothing here leads to them.
- `P` is the vault's secret. It also makes every app's `V_S` (wallet seeds in a vault whose V is P), the settings
  keys and the vault's state key.
- **`M` is the master**: one hardened step from P, of its own kind. From M: every app's extension, so every app's
  plain keys, extended keys and children; the first-contact key. NOT from M: P, `root`, the passkey's secret, the
  owner key, the active key, any `V_S`, any settings key. M IS FOR DECRYPTION AND NOTHING ELSE: no key that signs
  comes from it (section 8).

**The terminal.** THE OWNER'S RULING (2026-12-13, final): the terminal is handed **P, the passkey's secret for
the account on the network, IN MEMORY ONLY AND NEVER EXPORTED**; "the terminal command line is assumed a trusted
/ secure environment at least as secure as a browser". (Before the ruling the coordinator had chosen M with the
two older roots; that hand-off, record version 2, is gone. There is one path.)
Plainly:

- With P the terminal's vault is EQUAL TO HOME's in a browser for this account: every app's sealed messages and
  files, first contact, every app's sealed data and settings (`P_S = K(P, 4, app)`, the settings key
  `K(P_S, 6, app)`), and the wallets could be derived (the terminal has no operation that does).
- NO KEY GOES TO AN APP (his words: "it gives no apps the key... the apps ask the cli supervisor (home) to sign
  and home asks the cli vault to sign... keys never go to user uploaded wasms"). The layers: a view or a plugin
  (wasm) asks THE CLI SUPERVISOR (psicl: its broker stamps the app, `rust/psicl/src/appkeys.rs` `supervised`
  relays), the cli supervisor asks ITS VAULT PROCESS, and bytes come back: a box's secret, a signature, a public
  key, sealed or opened data.
- A key that signs statements is still a THIRD, NAMED item, not built (9A); `app-sign` is the app's child of the
  `sig` root, which the vault now derives from P.

The hand-off's payload is made in ONE place on each side (`Vault/ui/src/cli-login/terminal-secret.ts` writes it,
the terminal vault's `roots::Handed` reads it). psicl's vault process holds P IN ITS MEMORY ONLY, derives per app,
per call, for the app the broker stamps, and has no operation that gives P, M, an app's secret, a settings key, an
extension or a private key out.

THE EXPORT RULE (the review, 2026-12-13; extended to P by the owner's ruling): NO OPERATION RETURNS P, M, AN
APP'S SECRET, A SETTINGS KEY, AN EXTENSION, A CHILD PRIVATE KEY OR THE FIRST-CONTACT SECRET. A child's private
key with the public `Account` row gives the whole first-contact root (section 5), so the terminal's vault
answers decapsulations, public keys, signatures and an app's sealed or opened bytes, and nothing else of them.
WHAT HOLDS IT is first the construction: the answer types of the module carry public keys, shared secrets,
signatures and data and have no member for a private key, and the vault process has ONE table of its operations
(`vaultd.rs` `OPS`) which its dispatcher refuses everything outside of. WHAT THE TESTS ADD is the paths a fault
could still carry a secret along, each seen failing with such a fault planted and the interface unchanged:
- `rust/psicl/src/vaultd.rs` `no_answer_of_the_vault_process_carries_a_private_key_of_the_roots_or_of_the_master`:
  every operation OF THAT TABLE is asked (an operation in the table and not asked fails it), and every answer AND
  EVERY REFUSAL'S TEXT is searched for the named secrets: P, the app's secret, its settings key, a root's private
  key, the app's key under a root, M, the app's extension, its plain or extended private key, a child's private
  key, the first-contact private key, the app's child of it.
- `the_accounts_key_roots_are_in_the_vault_processs_memory_and_in_no_file_of_the_home`: no file of the home
  holds any of them, P among them.
- `no_host_call_of_a_view_or_a_plugin_brings_a_key_of_the_account_into_its_wasm`: a view and a plugin make every
  host call the cli supervisor answers from the vault, and everything they are delivered is searched for the same.
- the module's `rust/psibase_vault/tests/roots.rs` and `tests/sealing.rs`.
What they do NOT show: that no log line, no panic text and no memory image holds a secret (the core-file limit
is set to 0 by the vault process and the sign-in, held by a test; a debugger or root is not stopped).

**P HANDED TO THE TERMINAL, BUILT:**
- THE PAYLOAD, one place each side. The sealed sign-in record (VERSION 3) has `secret`: P's 32 bytes, hex, and
  no roots and no master. `rust/psibase_vault/src/roots.rs` derives `enc`, `sig` (`psibase_app_keys::root_private`)
  and M (`Master::derive`, generation 0) from it: the functions `psibase_app_keys/vectors/cross.json` holds to the
  browser's derivation, so they are the roots and the master version 2 carried (`tests/roots.rs` opens with them
  what was sealed to keys made from P outside the vault).
  REQUIRED ON BOTH SIDES: a page or a psicl of another version does not sign a terminal in with the other, and
  says so; there is no half hand-off.
- THE VAULT PROCESS holds P and what it derived IN ITS MEMORY ONLY (wiped on `roots-forget`, which the sign-out
  sends, and at its end; while LOCKED, in a box sealed to the lock's public key, in memory; no file, no form to
  store). A restart of the vault process needs a new sign-in through the browser. A use of a key (`roots::Use`)
  names WHICH key with the plugin runtime's own selector (kind, label, child); the APP is the broker's stamp.
  `app-decap` answers a box's secret under: the app's plain key under a label, a child of its extended key, the
  app's child of the first-contact key, or (the older form) its child of the `enc` root; each derived for the
  call, used and wiped. `app-pub` answers ONE PUBLIC KEY: the plain key's (33 bytes) or the extended key's (65).
- AN APP'S SEALED DATA (`rust/psibase_vault/src/sealing.rs`; host calls `app_seal(name, bytes)`,
  `app_open(name, sealed)`): the browser vault's `session.ts`, byte for byte. Key `K(P_S, 6, app)`; AES-256-GCM;
  bound text `psibase/vault/app-data/v1\n<chain hex>:<account>\n<app>\n<name>`; the sealed form is one packed
  record (version, a nonce of 12 bytes, the ciphertext with its tag: Vault ui `sealed-data.ts`); at most 256 KiB; names
  `[a-z0-9][a-z0-9._-]{0,63}`. The app is the broker's stamp and never an argument; a request whose chain of
  calls is not the app's own is refused (a plugin serving another app's view opens nothing of its own for it).
  THE SHELL: psicl's own shell is the terminal's dock, and like the web dock it may ask as `home` and as no
  other app (`AppSealCall::of_the_shell`; `Supervisor/DOCK-APPS.md`, "An app's settings").
  THE GAP (known, not built): `app_seal` / `app_open` as a PLUGIN's host call are answered by a terminal's host
  only. In a browser a PAGE has its app's data sealed through its supervisor's frame (`clientPlugin().seal`,
  `Supervisor/ui/src/host/seal.ts`), and the browser's host (`host/host.ts`) has no plugin-level call: a plugin
  that calls `app_seal` there is told "no such method". So the one plugin wasm does not behave the same in the two
  hosts for these two calls (KeyNotes' `keep_sealed` / `open_kept` are terminal-only and say so; the walk's
  browser side uses the page's call). The browser door, with the app taken from the broker's stamp as the
  terminal does, waits for the sessions and Web Terminal work; `psicl settings` reading Home's sealed
  preferences waits for `psicl settings` itself to land.
- NO KEY OF M's SIGNS. `app-sign` is the app's child of the `sig` root whatever is asked (9A is not built).
- FIRST CONTACT IS INCLUDED: the terminal opens what was sealed to the account in apps it never opened.
- WHAT A TERMINAL DOES NOT DO: publish. `app_publish` answers "no vault here" (4) as before, and the account's
  own row is published from a browser. So a terminal opens what was sealed to keys the account ALREADY
  published, and first-contact boxes; an account that has only ever used a terminal has no published key. And
  the ask stays browser-only (6C part 7). It has no wallet operation.
- THE CONSENT SENTENCE on the browser's page (`cli-login/page.ts`), as built: "The terminal whose code you type
  will be able to act as <account> until you replace the account's signing key. It will also be able to read
  everything sealed to <account> on this network, in every app, including apps you have not opened yet: what
  was sealed before today and what is sealed later. It is handed your passkey's secret for <account>: while the
  terminal's vault is unlocked it can open your apps' sealed data and settings, and your wallets could be
  derived from that secret. Replacing the signing key does not take that back. The terminal's vault keeps that
  secret in its memory only, never in a file: it is gone when that vault stops or you sign the terminal out."
- THE APPROVAL IS BOUND TO THE TERMINAL (the review's blocker, 2026-12-13; BUILT). Before, the record was
  sealed to whatever key the link carried and nothing was compared before the passkey: a look-alike link, or a
  local program that put its own key in the link, received what is handed (then M, now P). Now: the terminal asks WHICH ACCOUNT first, and
  shows a code made of ITS one-time key, the nonce, the port, the name its machine gives itself and that
  account (SHA-256 under the label `psibase cli-login v2`, 12 letters of a 31-letter alphabet without
  look-alikes, 59.45 bits, `XXXX-XXXX-XXXX`; the exact bytes and the vector are in the design page, "Signing in
  to the terminal client through the browser"). The page asks for the account and for THAT CODE, TYPED, before
  the passkey, computes the code of the key in its own link, and one function (`sealForTerminal`) seals, to
  that key only, and only when the two are equal. The page shows the machine's name as the terminal's own
  claim. The terminal takes no record for another account than the one it asked for. The page is served with
  `frame-ancestors 'none'` and itself shows nothing in a frame or when another page opened it; its button is
  enabled only by its own script. The link and the record are VERSION 3 (the code's label is unchanged); a page and a psicl of different
  versions say so in words. Tests, each seen failing with the fault planted: a link with another key and the
  terminal's own code typed is refused (unit: the sealing without the comparison; the code leaving out the key,
  or the account; in a browser: the page and the sealing comparing no code, where the walk sees a passkey
  prompt and a delivery that must not happen); a record for another account taken by the terminal; the page
  ignoring its opener. WHAT IT DOES NOT STOP: a person who types a code that a person or a web page GAVE them
  (the code is not a secret between the person and their terminal; whoever made a link knows its code); and a
  same-user program that reads the terminal's memory.
- psicl's OWN COPIES of the signing key and of M are overwritten when the record is done with (`handoff.rs`
  `Record`'s drop, `Wiped`), and the sign-in and `vault serve` set the core-file limit to 0 first
  (`handoff::no_core_file`). This narrows what a later memory image holds; it is not a guarantee about copies
  the allocator, serde or the terminal made on the way.
- OPEN: HOW READING IS TAKEN BACK. ONLY A NEW MASTER REVOKES: signing out of the terminal, replacing the
  signing key and stopping the vault process take nothing back from somebody who copied M. A new passkey makes a new P, so a new M and new published keys; what was
  sealed to the old keys stays readable by whoever holds the old M, and what moves to the new keys, when, and
  what the account's contacts see (every key "changed") is not designed. Generation (question 7) is the other
  lever and is as unspecified. Until one is built and walked the page says there is no way.
- WALKED: `KeyNotes/e2e/key-roots-terminal.mjs` (the terminal reads the note sealed in the browser to the
  published key; says the same key as the browser; opens a first-contact note in an app with no published key
  of the account's; `notes-y` does not open `notes-x`'s; signing and sealing from the terminal; the vault
  stopped).

## 3A. The terminal's vault is locked (the owner, 2026-12-13; BUILT: `rust/psicl/src/lock.rs`, `vaultd.rs`)

The owner: "socket gate locked except for the login handoff used for importing keys to the vault."

WHY. The terminal's vault process answers on a socket (`<home>/vault.sock`). Before this section any program
of the same user that reaches the socket could ask it to open every box of every app, first contact
included, silently, for as long as the process lived (the review, 2026-12-13: the decap oracle). The lock is
the bar against that while the person is away. It is MANDATORY: there is no unlocked-forever setting.

WHAT IT PROTECTS, exactly: what exists only in the vault process's memory, the account's roots and its master.
The signing key is on disk as before (E): the lock is one more gate in front of its use through the vault,
and no protection of its file.

1. THE PASSWORD. One vault password per home, at least 8 characters. It is the person's, typed, and psicl
   never stores it: no file, no Keychain item, no environment variable. `<home>/vault.lock` (0600, JSON) holds
   what is not secret: a salt, scrypt's cost, the idle time, and a P-256 PUBLIC key, the lock's. The lock's
   private key is DeriveKeyPair (RFC 9180, 7.1.3) of scrypt(password, salt; N = 2^17, r = 8, p = 1: 128 MiB
   a guess), made when the password is typed and dropped after use. (A MEMORY-HARD FUNCTION WAS ALREADY IN THE
   TREE: scrypt 0.11.0, which the node's own secrets file uses, `rust/node/Cargo.lock`; psicl's workspace
   takes the same version. argon2 is nowhere in the tree.) A `vault.lock` of lower cost than psicl writes, or
   of another form, is not used and is not "no password": the vault refuses everything and says to reset.
2. LOCKED IS HOW THE PROCESS STARTS, and what it holds then is: the lock's public key; and, for each account
   that was handed in, its two roots and its master AS ONE BOX SEALED TO THE LOCK'S PUBLIC KEY (HPKE, the
   suite of the sign-in, the account's name in the `info`; in memory only, never a file). The vault module
   holds no root, no master and no unlocked signing key. A locked process has nothing usable: its memory
   gives sealed boxes, and opening one takes the password. (As far as psicl's own copies go: the request's
   texts and its frame are overwritten after each request. Memory the allocator or the wasm runtime freed is
   not scrubbed, and a debugger or root is not stopped.)
3. LOCKED, EVERY OPERATION IS REFUSED with one sentence ("the vault is locked: unlock it with its password
   (`psicl vault unlock`, in a terminal)"), but these, which are ONE TABLE in the code (`WHILE_LOCKED`):
   `status`; `unlock_vault`; `set_password` (only while none is set); `take_in`; `lock_now`; `stop`.
   LOCKED, `status` NAMES NO ACCOUNT: whether a password is set, locked or not, the idle time, the seconds
   left, the wrong tries since the last unlock, the wait before the next try, and HOW MANY accounts were taken
   in while locked. So a program of the same user cannot learn from a locked vault which accounts are signed
   in here. `names`, `public` and `has_roots` are refused with the rest. Which accounts were taken in, and
   when, is told at the unlock and while unlocked.
4. `take_in` IS THE HAND-OFF'S IMPORT, ONE OPERATION (it replaced names + put_aside + import + hold_roots;
   `hold_roots` is gone): the account's signing key, to its file under its passphrase as before; and its
   roots and master, sealed to the lock's public key. Locked, nothing of it stays in the module (the module
   seals the key's file and is told to forget at once). It answers the signing key's PUBLIC key and whether
   the vault is unlocked. LOCKED, IT IS ACCEPTED ONLY IF (a) the vault has neither a key file nor a box for
   that account, or (b) the signing key handed in IS the key on file for the account (the same public key):
   whoever hands that in already holds the account's key. Anything else replaces something, and replacing
   needs the vault unlocked. So a program cannot swap an account's roots for its own while the person is
   away: it has no signing key of the account's. It CAN plant keys for an account the vault never had. A
   plant is never answered from without the unlock (3), the real sign-in for that account then differs from
   it and needs the unlock, which replaces both in one act; and AT EVERY UNLOCK THE PERSON IS SHOWN WHICH
   ACCOUNTS WERE TAKEN IN WHILE LOCKED, by name and when, so a plant is seen.
   A LOCKED TAKE-IN NEVER CHANGES WHICH ACCOUNT THE TERMINAL ACTS AS (`signin.rs`): the keys are kept, the
   node is not asked (nothing can sign), the session stays whose it was, the browser's tab is told the
   terminal was not signed in, and the screen says to unlock the vault and then choose the account.
5. `unlock_vault(password)`: derives the lock's key, compares its public half with the lock's, opens the boxes
   into the module. psicl then unlocks the signing keys as before. WRONG TRIES are counted by the process,
   whichever connection they come over; after three the next try waits 1 s, then 2, 4, … to 64 s, and a try
   that comes before its time is not looked at (not even a right one). `status` says how many since the last
   unlock, and the wait. THE PERSON WHO UNLOCKS IS TOLD, in the terminal's own words, wherever it is asked:
   "While unlocked, other programs you run can ask this vault to open sealed data." (`lock::WHILE_UNLOCKED`;
   for the Settings view to show too.)
6. IDLE RE-LOCKS; it no longer ends the process. The module is told `lock` (unlocked keys, roots and master
   gone); the sealed boxes stay. THE CLOCK IS RESET ONLY BY A SUCCESSFUL OPERATION WHILE UNLOCKED, and by the
   unlock. A refused request, a request while locked, `status` and a bare connection do not reset it. 900
   seconds unless changed (30 s to a day); kept in `vault.lock`; changed only while unlocked. `$CLPSI_VAULT_IDLE`
   is gone: a variable any starting program sets is no place for it.
7. WHO UNLOCKS. A person at a terminal: `psicl vault unlock` asks for the password there (the first time, to
   choose one), and so does every psicl command that needs a key, and `psicl` itself before it takes the
   screen over when an account is signed in. A test gives it on standard input
   (`psicl vault unlock --password-stdin`; on a home with no password that sets it). A SIGN-IN AT A TERMINAL
   ASKS FOR THE VAULT PASSWORD BEFORE IT SHOWS THE LINK, and does not go on until the password opens the lock
   (see B). A program with no terminal (an agent, a broker process, `--no-browser`) cannot unlock: a locked
   vault answers it the one refusal; once the person has unlocked, its requests work until the idle time.
   AN EXPORT ASKS THE VAULT'S PASSWORD EVERY TIME, UNLOCKED OR NOT (the owner: the password "protects an
   walkaway from the keyboard and export requests"): the vault process answers `export` only with the
   password in that request (`vaultd.rs`, `step`), a wrong one is a wrong try like any other, and `psicl key
   export` asks for it at the terminal (`--password-stdin` for a test: one line; with neither, refused). So
   inside the idle time, whoever is at the keyboard signs and opens, and takes no key away in clear THROUGH
   THE VAULT (limit E stands: the signing key's file and its kept passphrase are the same user's to read).
   There is no password in the environment: that would hand it to every program of the user, which is what
   the lock exists to stop. NOT BUILT: asking for the password inside the running screen when the vault locks
   itself during a long session (the views then show the refusal, and `psicl vault unlock` in another
   terminal goes on); the Settings view is the place for it.
8. THE PEER. As before the socket is the user's alone (0600) and the peer's user is checked. Added: the peer's
   executable must be this psicl's (macOS: `LOCAL_PEERPID` and `proc_pidpath`; Linux: `SO_PEERCRED` and
   `/proc/<pid>/exe`; any other system: refused). THIS STOPS ONLY A CASUAL SCRIPT that opens the socket
   itself. It does not stop a program that runs psicl, or one that replaces it, or one that writes to a
   running psicl's memory. The lock is the bar.
   ON LINUX IT STOPS LESS, AND THIS IS THE WHOLE OF IT (`vaultd.rs` `peer_verdict`): a same-user peer whose
   program the kernel does not let the vault process read is ANSWERED WITHOUT ITS PROGRAM BEING KNOWN. The
   kernel refuses that read (EACCES) of a process that made itself undumpable (proc(5): reading
   `/proc/<pid>/exe` is a `PTRACE_MODE_READ_FSCREDS` check; ptrace(2): denied where the target's dumpable
   attribute is not 1 and the caller has no `CAP_SYS_PTRACE`), and psicl's own sign-in is such a process (it
   holds the account's keys, so it writes no core file) and goes on to be the terminal's session. Nothing an
   unprivileged process may read says which program an undumpable process runs, so there the check turns away
   a script that opens the socket as it is and NOT one that first calls `prctl(PR_SET_DUMPABLE, 0)`. What
   holds on Linux is the socket's mode, the peer's user and the lock. Also Linux: a program whose file was
   replaced since it started is known by its path as written (the kernel marks it ` (deleted)`), so that a
   vault process from before an update is still told to stop by the psicl that replaced it; macOS compares
   the two files as before.
   WHERE AN OPERATOR LOOKS, IT IS SAID: `psicl vault status` on Linux ends with one line, "on Linux the vault
   does not verify which program asks it: any program you run as this user can ask. What protects the keys is
   the lock" (`vaultd::peer_check_note`); and each connection answered that way is in the log a developer
   asked for, "vault: accepted, program not readable (pid N: ...)".
   THE VAULT PROCESS SAYS EVERY REFUSAL, with its reason, in the log a developer asked for (`PSICL_LOG`): a
   peer turned away (both programs' paths, or why the peer's could not be said) and an operation refused (its
   name and what its asker was told). Never an account, a key or a password.
9. FOR A SETTINGS VIEW (functions of `VaultClient`, no screen here): `status()` (`vaultd::Status`),
   `lock_now()`, `unlock_vault(password)` (answers the status, whose `taken` is to be SHOWN),
   `set_password(old, new)`, `set_idle(seconds)`, `reset()`; and the sentences `lock::LOCKED`,
   `lock::NO_PASSWORD`, `lock::WHILE_UNLOCKED`. THE REQUEST'S SHAPE is such that one more member (a caller's
   token, see A) can be added after the others without changing what they mean; none is there now.

HOW THIS STANDS TO THE OWNER'S EARLIER RULING (keys derive from the passkey; nothing sits under a per-device
password). Said straight: NOTHING ON DISK IS OPENABLE BY THE VAULT PASSWORD. `vault.lock` holds a salt, a
cost and a public key. But the password DOES open a seal: the one over the boxes that exist only in the
running process's memory. And the file lets a program of the same user guess the password offline (128 MiB
of scrypt a guess, and the password's own strength, are the bar); a guessed password is of use only against
the live process, by asking its socket to unlock. So it is a password-derived key, guarding memory, with an
offline-guessable verifier on disk. THE ALTERNATIVE is a bare flag: the process holds the roots in the clear
and merely refuses while "locked"; then nothing is derived from a password and no verifier that helps a
guess need be kept (a slow hash of the password still would be), and a locked process's memory gives the
roots to whoever can read it. IT IS HIS TO CHOOSE, and built so that it is one change: the seal is all in
`lock.rs` (`LockFile::seal`, `LockFile::opens`, `lock::open`), and `vaultd.rs` knows only those three.

WHAT THE LOCK DOES NOT STOP. Stated limits, not oversights:

A. WHILE UNLOCKED, any program of the same user can still ask the socket (through psicl). The lock covers the
   time the person is away and the idle time, not the time they are working; the person is told so at every
   unlock (5). THE RECOMMENDED NEXT STEP is unlock PER CALLER: the unlock answers a token, every request
   carries it, and a caller without one is refused even while another is unlocked (a terminal lends it to its
   broker process as it lends passphrases). Not built; put to the owner.
B. `vault.lock` IS A FILE OF THE USER'S. A program of the same user can replace it with a public key of its
   own before the vault process next starts; boxes taken in while locked would then be sealed to ITS key.
   Nothing on the machine tells the two locks apart except the person typing the password, which is why a
   sign-in at a terminal asks for it first (7). A sign-in with no terminal takes in while locked, unverified.
   AND the offline guessing said above.
C. NO PASSWORD YET, on a new home: the first `set_password` wins, and any program of the user can be first.
   If it was not the person, their password fails, they are told, and `psicl vault reset` (drops the lock
   and every sealed box; the key files stay) is the way back. That is denial, not reading. `reset` is open
   to any program of the user too, and is denial too: it makes nothing readable.
D. WHEN THE PROCESS ENDS (a restart of the machine, `psicl vault stop`) the sealed boxes are gone with it, as
   the roots were before; the next sign-in through the browser brings them again.
E. THE SIGNING KEY AT REST is unchanged (the owner's question 11, section 12): its file is still under a
   passphrase psicl made and keeps in the Keychain or in a file, which a program of the same user can read
   and use WITHOUT the vault. The lock is one more gate in front of `unlock`, `sign` and `export` through
   the vault; the two secrets are not folded into one here.
F. UNATTENDED MACHINES (nobody to type a password) have no way to unlock. OPEN, the owner's.
G. `Cross-Origin-Opener-Policy` for the sign-in page is NOT set: neither site server can set a response
   header other than the content policy for a page today (`Sites.cpp` `setcsp`; the Files site's `_csp`).
   The page's own check of `window.opener` is the only bar there until one can.
H. LINUX: THE HAND-OFF WAS REFUSED THERE AS PREDICTED (one run of `sign_in_phase.py` on Ubuntu 25.10: the
   sign-in is undumpable, the vault process could not read its program and told it "the vault process answers
   psicl only"), AND THE MENDED CHECK (3A item 8) HAS NOT BEEN RUN THERE AGAINST AN UNDUMPABLE PEER. It is
   compiled in the Linux build, and ctest's `rs-test-terminal` runs psicl's tests there, the unit tests of
   the check's rules among them. Those run on any system, and what the kernel answers of an undumpable peer
   is not among them: that part is written from proc(5) and ptrace(2). DO NOT USE ON LINUX before
   `sign_in_phase.py` has run there again.
I. A VAULT PROCESS OUTLIVES THE psicl THAT STARTED IT. After psicl is replaced, the process of before still
   runs with the rules of before (one from before the export rule answers an export without the password).
   Every answer of the process carries the number of what it speaks (`vaultd.rs` `VERSION`), and psicl uses no
   answer with another number or none: it refuses in words that say how to end that process and to do it
   again. A process that answers psicl is ended by `psicl vault stop`, which is still said to it. One that
   turned this psicl away as another program turns its stop away too: psicl says to end it directly, as a
   process, and names the psicl that started it as a way before that one only where the process's reason is
   that this psicl is another file, or where it gave none (`vaultd.rs` `Known::ends`).
   Processes from before this number are refused the same way.
J. THE SETTINGS VIEW IS NOT BUILT: the lock has commands only (`psicl vault status | unlock | lock | password
   | idle | reset`).
K. GUESSING OFFLINE: `vault.lock` gives a guesser the salt and the lock's public key; one guess is one scrypt
   at N = 2^17 (128 MiB, about half a second a core) and one multiplication. The only test of a password is
   its length, 8 characters. A common password falls in hours.
L. THE CODE IS NO SECRET: a person who started no sign-in, is given a link AND a code, and then pastes the
   page's text back to whoever gave them is phished as before.
M. `wallet_test.py` RUNS TO ITS END with the locked vault (one run on a fresh chain, every phase, C10 =
   `sign_in_phase.py` among them; two checks of C14 need a kept older build and are skipped in words). What
   stopped it before were causes of its own, most of them the driver's (stale since the modules moved to
   `client/`, `cli/`, since the welcome payment is claimed by the account, and since the sign-in screen
   changed). ONE WAS THE PRODUCT'S: the sign-in screen cut a sentence at the terminal's right edge (the paste
   screen lost "Paste it only here.", the other-version refusal lost "Update the older one."): it wraps what
   it says to the width now (`signin.rs` `frame`), and the driver's checks at 120 columns are what catch a
   sentence cut there. The driver's own two rules are checked in its vault phase, each by a planted fault: the
   test-home guard (a guard that does not follow a link out of the temporary directory starts a vault there:
   caught, with the homes named) and the stop by the vault's own pid (a stop that only asks leaves the process:
   caught). `pty_test.py`: see the landing note.

TESTS, each by a planted fault (the owner's rule: a test that no fault of the implementation can fail shows
nothing). Each fault below was put into the code with the operations unchanged, the named test seen to fail,
and the fault taken out. In `rust/psicl/src/vaultd.rs` and `lock.rs`:
- the lock's check taken out of the dispatcher (a locked decapsulation is answered); the process starting
  unlocked; `lock_now` not telling the module; the unlock not opening the boxes; a box holding its text in
  the clear (`a_locked_vault_answers_nothing_of_a_key_and_holds_nothing_usable`, which asks EVERY operation
  of the table that is not in the locked table);
- a refused request moving the idle clock; `status` moving it; a successful request not moving it; the idle
  time never locking (`the_idle_time_runs_from_the_last_successful_operation_and_a_refused_one_does_not_move_it`);
- a locked `take_in` accepting a signing key that is not the one on file; leaving the signing key unlocked
  in the module; the locked `status` naming the account; what is taken in while locked not recorded for the
  unlock (`a_locked_vault_takes_a_sign_in_only_where_it_replaces_nothing_and_says_at_the_unlock_what_it_took`);
- any password taken as the lock's; a try taken while the wait runs; wrong tries not counted; a new password
  leaving the boxes under the old one; the password changed while locked; a short password taken
  (`the_password_unlocks_wrong_tries_wait_longer_each_time_and_a_new_password_seals_the_boxes_anew`). THE
  COUNT IS THE PROCESS'S, not a connection's: that is by construction (one field of the one server), and the
  test's requests are each as a new connection's;
- an unlocked vault answering `export` with no vault password, or not counting a wrong one there
  (`an_export_is_asked_the_vaults_password_every_time_though_the_vault_is_unlocked`);
- the unlock stopping at the first box that does not open and locking again; the dropped box kept
  (`a_box_that_does_not_open_is_dropped_and_named_and_the_unlock_goes_on`: one such box is DROPPED, the
  others are held, and the unlock's answer and `status` name the account until the next lock);
- a locked take-in over the same signing key keeping the box of before
  (`a_locked_take_in_with_the_same_signing_key_replaces_the_roots_and_the_unlock_names_it`);
- the answer of a vault process of another version used
  (`psicl_refuses_in_words_a_vault_process_of_another_version_and_can_still_stop_it`, which plays a process on
  the home's socket);
- the peer's program not looked at in the accept loop (`rust/psicl/tests/vault_peer.rs`, which starts the REAL
  process and asks it from the test's own program, which is not psicl; and has psicl itself answered);
- the account's name left out of a box's seal; a `vault.lock` of lower cost read as a lock (`lock.rs`);
- `take_in` writing the roots to a file of the home, or answering them; `put_aside` leaving the box (the two
  older tests of section 3, which now ask the lock's operations too).
With the real processes (the walk `key-roots-terminal.mjs` of the KeyNotes package, which is not in this
tree; a scratch chain, headless browser):
- the peer's program not looked at: a program that is not psicl (the walk's own node) opens `vault.sock` and
  must be turned away: the refusal BEGINS with the standing words "the vault process answers psicl only"
  (`vaultd.rs` `ANSWERS_PSICL_ONLY`) and goes on to its reason;
- a locked take-in going on to sign the terminal in: with the vault locked, the sign-in through the browser
  must leave `whoami` naming nobody, the tab told the terminal was NOT signed in, the locked `status` counting
  one and naming nobody, and the unlock naming the account.
NOT TESTED, said so: that the sign-in screen asks a PERSON for the vault password before the link (the
screen's stage is built; the drivers have nobody at the screen and unlock beforehand); the peer check on
Linux as the kernel answers it (its rules are unit-tested on any system: `vaultd.rs`
`on_linux_an_undumpable_peer_is_answered_and_a_replaced_program_is_still_this_program`; the peer check's
faults in `vaultd.rs` and `tests/vault_peer.rs` were planted and seen on macOS, and the check's Linux branch
is not compiled on macOS: what is so on Linux is said in H above); memory after a lock (2).


## 4. Who may ask what, and the bounds

Unchanged: only a PLUGIN asks (`broker.rs` `app_key_call`: `call.kind != Kind::Plugin` is refused); the app is the
broker's record of whose module sent the request; the account is the host's user; the vault's frame answers `ks/*`
to Supervisor's `host` only; no answer is a private key, an extension or M.

- WHERE DECRYPTION IS DONE. The vault answers one KDF secret a box and the plugin opens the box with it: the form
  of the 12 December design. (The owner's ruling of 2026-12-10, quoted in `session.ts`, "all encryption and
  decryption is done here and the result passed back", was about an app's SETTINGS: bytes in, bytes out. It is not
  claimed for this.) What holds for every kind of key here: the private half is made in the vault, used and wiped.
- `app_decap`: 1 to 256 items; a context of 1 to 256 bytes; `key` one of `plain(label)`, `child(label, selector)`,
  `first-contact` (no argument: the child is the stamped app's).
  - `expected`, empty or 33 bytes: THE PUBLIC KEY THE BOX WAS SEALED TO, as the caller has it: for `plain` the
    app's published key; for `child` and `first-contact` the CHILD's public key. The vault compares it with the
    public key of the private key it derived; another is `other-passkey` and no secret is answered.
  - It answers a secret for EVERY well-formed item, whether or not that secret opens anything: a plugin learns
    nothing from the vault about a wrong box, only from its own AES-GCM check. Calls are not counted (what they
    cost is the device's own time).
- Labels: the form above; at most 32 distinct labels an app a session (the broker counts). Ours, not his.
- THE RULE THAT STAYS: a child private key under a published extended key never leaves the vault or the terminal's
  vault process. It no longer guards everything: it guards that extended key's children.
- A plain key's private half does not leave either. If one leaked it would cost that key only.

## 5. First contact

A writes to B in app X.

1. A's plugin asks the directory `keysOf([B], X)` (one query). It answers, an account: B's `AppKey`
   row if there is one, and B's first-contact extended public key if B has an `Account` row.
2. Row: seal to it. No row, but a first-contact key: A derives `child = CKDpub(first-contact, X's number)` and
   seals to that, with the same KEM and box, scope `(network, B, X)`. Neither: B has not signed in since this
   shipped; the app holds the message as today ("no-roots").
3. THE BOX HAS NO TAG of which key it was sealed to. The receiver's plugin tries its own key, then first contact
   (two `app_decap` calls only where both kinds wait). An app may say the kind in its own envelope.
4. WHICH APP MAY OPEN IT: the vault derives the first-contact child for the app the broker stamped and no other,
   and the app's number is also in the KEM's info. App Y's plugin asking gets Y's child and a secret that opens
   nothing of X's.
5. B opens X for the first time: X's row for B is pending and rides B's first transaction from X's page (section
   6A); until then A keeps sealing to the first-contact child. X's plugin opens what
   waits, first-contact boxes with `key = first-contact`. What it read it keeps in its own device store. NOTHING IS
   RE-SEALED on the chain or in a mailbox: an old first-contact box stays readable by B's vault (and B's other
   devices) through the same child.
6. A learns of B's row the next time it asks the directory, which it does before a send to a key it holds only as
   first-contact, and when anything arrives from B. A pin moves first-contact -> app key and NEVER BACK. There is
   nothing to re-key: each message is sealed for itself.
7. B's app SHOULD REFUSE a first-contact box from a sender it has already answered under its row: first contact is
   a door for strangers, and every box left behind it adds to the one class of data a first-contact leak costs.
8. FLOODING: anyone signed in can seal to anyone's first-contact child for any app. Where such boxes wait and who
   pays for them is each app's matter (Chat's knock, Mail's mailbox), not this note's.

What it costs: one first-contact child private key together with the published extended key gives the
first-contact private key, and with it every first-contact box of every app of that account. Nothing else.

## 6. The rows, the writer, the reader

Service `key-roots` (the name stays: it still holds roots). Rust, written to `doc/consensus/host-api.md` and
formatted with plain `cargo fmt` (the tree has no rustfmt.toml).

```
Account  { account, version, suite, first_contact: [65] }            pk account
AppKey   { account, app, kind: 1 plain | 2 extended, key }           pk (account, app)
publishAccount(suite, firstContact)
initAccount(account, init)                                           (section 6B: auth-sig alone)
publishAppKey(app, kind, key)
removeAppKey(app)
```

- WHO MAY WRITE: the account, `get_sender()`, in a transaction it signs. No sponsor path. Every key is checked to
  be a point of the curve; lengths.
- ONE ROW AN APP, AND WHAT IT HOLDS. The app chooses ONE kind for its row; the key is its key of that kind under
  the label `enc`.
  - PLAIN (the default; a messaging app's inbox): one key. Nobody derives anything from it. A leak of its private
    half costs that key.
  - EXTENDED: anyone derives a child public key a purpose from the row (a room, an inbox, a statement), so one row
    serves many purposes. What it costs: ONE child private key together with the row gives the app's extended
    private key and so every child, contained to that app. The child private keys therefore never leave the vault.
  To change kind is to remove the row and publish again. NO CASE FOUND THAT NEEDS A SECOND ROW: an app that wants
  an inbox and rooms publishes the extended key and uses a child for each. (Signing option (b) of section 9 spoke
  of a `sig` row beside `enc`; under one row it would be a child of an extended row, or it is not option (b).)
- THE TWO `publish` ACTIONS ONLY CREATE, AND NEVER ABORT FOR WHAT THE CHAIN ALREADY HOLDS. They ride in the
  person's own transaction (section 6A), so a refusal would take the person's transaction down with it:
  - no row: the row is written;
  - the SAME row is there: nothing is done, and the action succeeds;
  - ANOTHER key is there (another passkey's device got there first): nothing is done, and the action succeeds.
    The device learns it the next time it reads the row (`other-passkey`), as with the roots today;
  THERE IS NO OTHER BOUND: an app has its one row and can write no other, so what one app publishes can never
  deny another app its row, and there is no `full`. No bound of the account in all is proposed (it would count
  apps; what limits the whole is what storage costs the account).
  They abort only for arguments that are not what the service takes (a key that is no point, a wrong
  suite): the host never sends such a thing, having checked the form and taken the key from the vault.
- NOTHING REPLACES A ROW. An `AppKey` is replaced by `removeAppKey` and a new publication (so it has no version).
  The `Account` row keeps `version` (1) for the one replacement that is known to come, a passkey change, whose
  action is not written until question 3 is answered.
- `removeAppKey`: the account's own, sent from Home's account panel by the platform's own path (the dock's
  `key-roots` door that the press uses; it is denied to every page and plugin). THE PANEL (rows an app, Remove) IS
  BUILT BEFORE ANY HOST APPENDS. The storage it frees is credited to the account that removes it, as everywhere.
  REMOVE AND PUBLISH DO NOT ROTATE A KEY: the same passkey makes the same key for a label. They only hand the row
  to another passkey. A remove and the new publication go in ONE transaction, so that another device's pending
  entry cannot slip between them.
- `key-roots` stays on the denylist of `Supervisor/ui/src/host/consent.ts`: no page or plugin can have any of
  its actions signed. The ONE exception is the pinned suffix of section 6A, which the host adds itself.
- Sealing to ONESELF needs no row: `app_pub` answers the key and the plugin seals to it (Files' file keys).
- QUERIES (pql only): `account(account)`, `keysOf(accounts <= 64, app)`. Each entry has a `state`:
  `key` (with its kind), `first-contact` (no row for this app), `no-keys`, `no-account`.
- "READABLE BY ANYONE SIGNED IN" IS ENFORCEABLE ON HEAD AS IT IS, and the present query service does it
  (`query-service/src/lib.rs:141-152`): `serveSys(request, socket, user: Option<AccountNumber>)` is given the
  session's account by http-server; a request with no session, on another host, or made through another app
  (`X-Psibase-Via`) is nobody's and every query answers `permission denied`. Nothing is missing.
- WHAT THAT MEANS, PLAINLY: any signed-in account can learn, for ANY account and app it names, whether that
  account has a key in that app (64 accounts a query, any app: it can sweep). The owner accepted that apps are
  revealed. And the rows are chain state: whoever runs a node reads them without asking; node-local services do
  (x-files reads the table directly).

## 6A. Publication rides on something the person is already doing

THE OWNER'S RULING (2026-12-13, to the coordinator): "it should probably bundle it with something the user is
already doing. An unprompted (not user initiated) signing needs to be pre-approved by the user... actions on
existing tranacstions are far cheaper than new tranaction per action".

So: NO transaction is made for a publication unasked, neither for an app's row nor for the `Account` row. (This
also ends what `host-entry.ts` does on this branch today: `ensureRoots` sends `key-roots::set` alone, 1.5 seconds
after any page of a signed-in account loads, with nobody asked.)

### The two older key roots ride too (`key-roots::set`; the coordinator, 2026-12-13; BUILT)

WHY THEY ARE STILL PUBLISHED AT ALL. The hosts' `x-files` checks an account's signatures (root orders, sessions)
against the account's two OLDER key roots (the `Roots` row, written by `key-roots::set`). Under "no legacy" that
reader does not get a second path: it MOVES TO THE STATEMENT KEY WHEN SECTION 9A LANDS, AND `set` THEN GOES AWAY
WHOLE: the action in the suffix, its line in the check (`SUFFIX_ORDER`), `packSetRoots`, `OwnKeys.roots`, the
vault's `ks/roots` for the host, and the `Roots` rows' last reader. Until then an account needs the row before
its first root order, so it is published the one way everything else is:

- `set` RIDES A TRANSACTION THE PERSON ALREADY MAKES (the first is usually the one that chooses their hosts; any
  transaction from any app's page is fine), as THE FIRST ACTION OF THE SUFFIX, while this device does not know
  the account's pair to be on the chain. `Supervisor/ui/src/host/publications.ts`: the row is read
  (`roots(account)`) and the vault is asked (`ks/roots`) before each append; added only where the account HAS NO
  PAIR. The same pair there is remembered for a day (the mark `older-roots`), another passkey's pair is
  remembered and nothing is ever added over it. A vault that says the keys and NO roots (it makes none, or
  `ks/roots` alone failed just then: the two are not told apart): once, the one transaction that follows goes
  without asking for them and the one after asks again; twice running, it is not asked for them for a day.
- THE PRESS IS GONE, and so is everything that served it: Home's row "Publish my older key roots", the dock's
  `key-roots` request (common-lib messaging, Home `carry.ts`, Supervisor `frame.ts`, `host-entry.ts`), and
  `ensureRoots` / `rootsAsked` / `rootsState` of `publish-roots.ts` (which keeps the dock's `key-rows`: the list
  and the person's Remove). No transaction of its own is made for the roots by anything.
- THE CHECK ADMITS EXACTLY THAT ONE MORE ACTION (`Supervisor/ui/src/host/consent.ts`): the suffix is now at most
  `set`, `publishAccount`, `publishAppKey`, each at most once, in that order; `set` is held byte for byte to
  `packSetRoots(the vault's two roots)`: `expectVersion` 0 (create only, never a replacement), the one suite,
  the pair the vault of THE ACCOUNT THE TRANSACTION IS SIGNED AS says now. Every other method of `key-roots`,
  and `set` anywhere but there, is refused as it was.
- `set` FROM NONE IS A NO-OP OVER A ROW (`KeyRoots/service/src/lib.rs`, `set` with `expectVersion` 0): where
  the account has a pair, this one or another passkey's, the service does nothing and the action succeeds, as
  `publishAccount` does. The pair there is never written over and the one offered is never adopted. So THE
  PERSON'S TRANSACTION NEVER FAILS FOR WHAT THE HOST ADDED: in the race with another device of the account
  (its `set` landed between the host's read and the block) both devices' transactions apply and there is one
  row. The host still adds `set` only after its read found no pair (over one it would be a paid action that
  does nothing), and does not take "my transaction with `set` applied" for "my pair is there": the read
  before the next append says which pair it is (`same`, or `other`). There is NO second sending of anything.
  A change of the roots (`expectVersion` n > 0) is refused as before when the version is another.
- Tests, by the fault each catches (planted one at a time, `publications.test.ts`, `consent.test.ts`,
  `app-keys.test.ts`): a fourth method admitted as a suffix; any `set` accepted without comparing its bytes; a
  replacing `set` (version 1) packed; `set` accepted twice, or not first; an action of the suffix sent by
  another account signed; the host saying another account's roots to the check; `set` appended when the pair is
  already published, or over another passkey's pair; a directory answer for ANOTHER ACCOUNT taken as this
  one's; the pair riding two transactions at once; carried again on the retry after a refusal, or after two
  refusals; added from the terminal page, or to a transaction to be confirmed; the roots
  made one of the all-or-nothing keys; a vault with no roots asked on every transaction. All caught. On a chain:
  `KeyNotes/e2e/key-roots.mjs` (no row in the panel; no roots before the first ordinary transaction; ONE
  transaction pushed for it and the roots there after; the next transaction and a second device's push one
  each and are not refused).
- ANOTHER PASSKEY'S PAIR IS SHOWN. Since nothing fails for it, the host's read is the only place the mismatch
  surfaces: it marks `older-roots` as `other`, and the dock's `key-rows` answer then lists one more row with no
  app's name, `kind` 4 (`KIND_ROOTS`), `other` (`publish-roots.ts`), only where the mark is there AND the chain's
  pair and the vault's differ at that moment (a mark can be stale). Home shows it in the account's panel under
  "Published keys" with its sentence, and it counts for the account button's notice. IT HAS NO REMOVE: the
  directory never removes roots and this origin sends no replacement. Faults caught (`publish-roots.test.ts`,
  Home's `carry.test.ts`): the row listed on the mark alone; the row not listed; Home taking a roots row under
  an app's name. NOT TESTED: Home's drawing of the row (no walk makes an account with another passkey's roots
  yet; it is to be a step of `Supervisor/ui/e2e/manage-keys.mjs`, which can sign as an account with the key it
  exports).
- The service's own test (`from_none_over_a_pair_that_is_there_does_nothing_and_succeeds`) fails when "from
  none" over the same pair aborts (the service as it was), when it is written over the pair there, when it
  leaves a `History` row, when it moves `set_at`. The host's two race tests (`publications.test.ts`) play that
  service and fail when the host sends anything twice, or marks the pair `same` because its `set` applied.
- NOT TESTED: the race in a browser walk (two devices' first transactions in the same block); the claim that
  `x-files` then accepts a root order (the hosts' branch, not this one).

### Pending publications

The supervisor's host (`/host.html`, `host/host.ts`) holds, for the signed-in account, a list of PENDING
publications. It is in memory only: nothing is lost with it, because each entry is made again from the vault.

- THE ACCOUNT ROW is pending from the first moment a host of the account can ask the vault (`ks/account-keys`)
  and reads no `Account` row. It rides the account's NEXT TRANSACTION OF ANY KIND from any page.
- AN APP'S ROW is pending when that app's plugin calls `app_publish(kind)`, and only if the call chain was
  started by a view of the SAME app (the broker's `origin == app`; no page's open call need be at the root): a
  dependency's plugin cannot queue. It rides the next transaction THAT APP'S OWN PAGE causes (the page's app, as
  the check knows it from the origin, equals the row's app): for Chat, the first message sent.
- WHAT CAN BE WRITTEN WITH NO ACT OF THE PERSON ABOUT IT IS THEREFORE ONE ROW AN APP, of about 100 bytes, the
  app's own, by an app the person opened and that sent a transaction of its own.
- `app_publish` never waits and never sends. It answers what is true now: `published` (the row holds this vault's
  key of that kind), `pending`, `other-passkey` (the row holds another key), `other-kind` (the row holds this
  vault's key of the other kind: the person removes the row in Home's panel first), `no-vault`. A plugin calls it every time
  it starts: that is the whole queue's persistence.
- WHO PICKS THE KIND: THE APP, BY THE ARGUMENT OF `app_publish(kind)`, and that explicit argument is the whole
  declaration (the coordinator's choice, 2026-12-13). It is never inferred from which vault operation the app
  happened to call first (`app_pub` or `app_xpub`). Why not a key in the app's package manifest:
  - the row is create-only, so THE FIRST KIND PUBLISHED STANDS; a later call with the other kind is answered
    `other-kind`, queues nothing and changes nothing (tested), until the person removes the row;
  - the app chooses for ITS OWN keys in ITS OWN app. Its plugin can already have the vault open whatever is
    sealed to them, so a manifest takes no power from it; what an extended row weakens (an extended public key
    and one leaked child's private key give the parent's) is that app's keys only;
  - a manifest would add a read that can fail on the path to every first publication (the packages service: app
    to package to kind), and work in `cargo-psibase` and the packages service.
  While a row is only QUEUED, the app's last call decides its kind.
- THE PERSON'S REMOVE HOLDS (the coordinator, 2026-12-13). After Remove in Home's panel the app's next
  `app_publish` does NOT queue the row again: it is answered `removed` (a code of its own, 5), nothing rides, and
  what was queued is dropped. The hold does not lapse. WHAT TAKES IT AWAY: the person's own press in the same
  panel, where the app stays listed as "Removed — Publish again"; and the frame's taking back of a hold that
  the very press wrote, where its Remove failed and the row is known to be as it was: nothing left for the
  node (the vault did not sign, a failure before the push), or the node answered that the transaction did not
  apply and will not AND THE APP'S ROW, READ AFTER THAT ANSWER, IS STILL THERE. THAT ANSWER
  IS ONE OF TWO: status 200 and a failed trial, a failure in its block or an expiry; or status 500 with the
  node's refusal object as the whole body and a service as its cause (the push refused in its first look,
  before anything of it is kept: its time has passed, its sender's authorization). Not counted as that answer
  is one whose words end in "duplicate transaction". THE SECOND OF THE TWO SPEAKS FOR THE REQUEST IT ANSWERS:
  it says so of the transaction only where its bytes reached the node once, and only for a transaction that is
  not sequenced, as this one is not. The same bytes arriving a second time after the 8 seconds are answered
  "transaction has expired" also where the first arrival applied; the frame sends them once. SO THE FRAME
  DOES NOT GO BY THAT ANSWER ALONE: after it, and before the hold is taken back, it reads the account's rows
  once. THE APP'S ROW IS THERE: the hold is taken back and the press fails in the answer's words. THE ROW IS
  GONE (by this Remove or by another device's): the hold stays, and the rows are answered as after a Remove
  that applied, no failure. THE ROWS CANNOT BE READ: the hold stays, the dock is told under a code of its own
  (`refused-unread`), and the person reads "It is not known yet whether the key was removed. Leave Settings
  and open it again to see how it is listed now.": the node answered, so it is not said there that the removal
  may still happen. A
  failure from before the push sent nothing, and no row is read for it. (The panel's two other sends go the
  same way after that answer, with a mark in the hold's place: a wrong key's Remove of an app's row, by the
  same read of the rows, and the Remove of the account's own row, by the directory's own answer of whether
  that row is there. The row is there: the press fails and the mark stays. Gone: the mark is taken away as
  after a Remove that applied. Not read: `refused-unread`, and the mark stays.) A hold that stood
  before the press stays, whatever its
  Remove does; and so does the hold of a Remove that left for the node with its outcome not known (no answer,
  an answer that could not be read, status 500 with words or with the node as the refusal's cause, any other
  status that is not 200, the node's own word that it stopped waiting: the transaction lives 8 seconds and
  may still apply). Of the refusal with the node as its cause: the Rust node can send that object for a
  request the service had kept, where a run failed after the keep and the request was later closed with no
  reply; the C++ node sends it only for a request whose own failed run still owned it. The dock is
  told that under a code of its own (`not-known`), and the person reads "It is not known yet whether the key
  was removed: the removal may still happen. ...". Where the taking back itself fails, the dock is told under
  another (`hold-stands`), and the person reads what the Remove failed with and then that the app is kept
  from publishing the key on this device until they press Remove again.
  "Publish again" sends nothing; the app may then publish the key again: its plugin asks, and the row may go
  with a transaction the person makes in the app. The hold is a mark `removed` where the host's other marks
  are (the host's own table for the user and network, `published`, kept under the name `(host)`, which no
  account can have).
  IT IS PER DEVICE: another device of the same account, which never saw the removal, can publish the row again
  (the panel then lists it as published, hold or not). PROPOSED, NOT BUILT: keep the holds in Home's sealed
  settings file in the account's files (`files.<network>/@user/apps/home/...`, sealed with Home's key), so they
  follow the account. For: one press holds everywhere the person signs in. Against: the host would read and open
  a sealed file before the first `app_publish` answer on each device (a vault operation and a fetch on a path
  that today needs neither once a mark is there), a device that cannot read it must choose between publishing
  and never publishing, and writing it is a transaction or a file write the Remove press would have to carry.
  A middle way: the host keeps the per-device mark as now and ALSO learns holds from that file when Home has
  read it anyway (Home tells the dock's door), so the file is never on the path of a transaction.
- A PRESS IN THE PANEL CARRIES WHAT ITS ROW SHOWED (gofractally/psibase#3670). The list a panel shows can be
  older than the chain by the time it is pressed (another device published the row again, or removed it), and
  the same button would then do the other thing. So the dock's request says the kind the pressed row showed
  (`shown`: 0, removed and held; any other, a row with a key), and the Supervisor's frame compares it with the
  chain's rows, read once for whether the app has a row, and with this device's mark of the app, read whether
  there is a row or none, BEFORE it writes a hold, has the vault sign or sends anything; what it then does
  goes by what these said. A row shown with a key is removed only while the chain has a row for the app; a
  hold is lifted only while there is no row and the hold is there. In every other state the press fails in
  one sentence, "The list changed; look again.", told to the dock under a code of its own (`changed`), and
  NOTHING IS SENT, NOTHING IS SIGNED AND NO HOLD IS WRITTEN. (What the frame does do before that sentence,
  where the mark says the row holds another passkey's key: it asks the vault for the key it makes, which is
  no signature, and reads the chain's row a second time for the key in it; and where the press showed the row
  as another passkey's key, a mark it finds stale by that it takes away, as said below.) Home shows that
  sentence as it is, with no words of its own before it, and reads the list once
  more. (The line Home shows under the rows for a press that failed goes at the next press and when the rows
  are read again; that one look of Home's own leaves it.) The account's own row is not compared: its one
  button removes a key that is not this device's or removes nothing. The older roots' row has no button.
  A PRESS THAT SAYS NOTHING OF WHAT ITS ROW SHOWED (Home's dock says it with every press; a page that says
  none is another build's) is not done either, whichever row it names. The list did not change and looking
  again shows the same, so it fails in a sentence of its own, before anything is read: "nothing was done,
  because this page did not say what the list showed when the button was pressed. Load this page again." The
  dock is told it as any other failure, and Home shows it after "Not removed: " or "Not changed: ".
  WHOSE KEY THE ROW WAS SHOWN AS HOLDING is said too (`other`: a key that is not this device's) and compared the
  same way, and the press is refused in that sentence only where looking again shows something else. A row
  shown as another passkey's key is removed, and not held, only while it holds one. Where no mark says so any
  more, the press is refused. Where the mark is stale (the row holds this device's key), the frame takes the
  mark away and refuses: the list says "another passkey's key" by the mark alone, so with the mark left it
  would read the same again. Where it cannot be told whose key the row holds, the press fails with "whether
  that key is this device's could not be told just now: nothing was removed". A row shown as this device's
  own that holds another passkey's key is refused where the list would now show it so; a row whose mark is
  past the lists' one page is never shown so, and its Remove is a wrong key's (removed, not held).
- What a device has learnt is kept in the device store, each for A DAY and then read again: `same`, `other`
  and `failed` (below). So a page with nothing pending loads no vault and reads no row, and a row removed
  on another device is found again within a day (until then `app_publish` may answer `published` of a row that
  is gone: a stated limit).

### How the action is appended (verified on this branch, which has land's code at 36d5e00103)

A plugin's transaction passes four places, and the first three each run `consent.ts` on the PACKED bytes:

1. `rust/psibase_broker` fixes the list: the plugin's actions, `under` / `joined` / evidence.
2. `host/host.ts`, `case "submit"` (line 821): builds `SubmitRequest`, runs `checkSubmit` (871), then
   `deps.submit`.
3. `host/frame.ts`, `sign` (185): builds `HostTransaction`, runs `checkSubmit` again (218), hands it to
4. `supervisor.ts`, `hostSubmit` (1395): freezes its own copy, runs `checkHostSubmit` (1319) a third time,
   feeds each action to the `transact` plugin as its own service's, and where the bytes leave compares the signed
   transaction with what was checked, action for action and byte for byte (`whyNotSigned`, 1467). Nothing is
   added after the check.

`key-roots` is in `DENIED` (consent.ts:390), so nothing can carry its actions today. THE CHANGE:

- NO COUNT IS CARRIED. A count would be the sender's claim. Each of the three checks FINDS the suffix itself,
  from the packed bytes: it walks back from the last action while the action is `key-roots`'s and its method is
  `publishAccount` or `publishAppKey`. That run is the suffix; it is then held to the pinned shape below, or the
  transaction is refused. The host adds the actions in `host.ts` between building `actions` and the first check,
  so all three checks and the last comparison see one list that already has them; `SubmitRequest` and
  `HostTransaction` gain no field.
- `checkHostTransaction` sets the suffix aside:
  `rest = actions.slice(0, actions.length - suffix.length)`, and `rest` must not be empty (a publication never
  travels alone by this path). EVERY branch reads `rest` only, so each keeps its rule untouched: OWN ("every one
  is the page's"), STANDING ("every one is s's"), JOINED, and the file store's pinned shape
  (`appFolderShape(rest, page)`: "the LAST is setAppPath" is the last of `rest`). No suffix is recognised for a
  page of `key-roots` itself (its own page sends its own actions as OWN, whole).
- WHY THE WALK BACK HOLDS (the review, with the lines): a plugin cannot name a service; the broker stamps every
  action with the calling plugin's own app (`broker.rs:1522-1523`), so only `key-roots`' own plugin could make a
  `key-roots` action. If it joined another app's transaction with its word, `joined` names `key-roots`: with the
  suffix set aside `rest` has no action of it ("is said to have joined, and no action is its", `consent.ts:555`)
  and `denied(j.service)` refuses again (556). Without its word the broker sets `confirm`, refused (498). And
  the check does not rest on any of that: whatever ends a transaction and is a `key-roots` publish action must
  be exactly the expected bytes, so the worst that could ever be added is the true key, early.
- WHERE THE HOST DOES NOT APPEND (each miss would fail the person's own transaction, so each has a test):
  the channel is the terminal page's (`isTerminal(channel)`); `call.confirm`; the page is `key-roots`' own; the
  list would pass the broker's `MAX_ACTIONS`; the installed service has no create-only actions (below); the
  device store says `same`, `other` or `failed`.
- THE INSTALLED SERVICE MUST HAVE THE CREATE-ONLY ACTIONS FIRST. Today's `key-roots` has only `set`, which
  aborts on an existing row. The actions and their no-op tests land, and are installed, before any host code
  appends (section 11). A HOST LEARNS IT FROM THE READ IT MAKES ANYWAY: the actions and the query `keysOf` are
  one package, so a directory that does not answer `keysOf` is an older one. The read fails, nothing is appended,
  and the directory is left alone for a minute (`UNREAD_FOR_MS`). No schema is read. There is no other behaviour
  for an older service.
- THE SUFFIX'S PINNED SHAPE: at most 1 `publishAccount` and then at most 1 `publishAppKey`, in that order.
  THE CHECK DOES NOT PARSE THEM. It BUILDS the one or two actions it expects and requires THE WHOLE PACKED BYTES
  of each to be equal (sender, service, method, arguments), so the check and the service cannot read an action
  differently:
  - `publishAccount(suite = 2, firstContact)` with the vault's first-contact key;
  - `publishAppKey(app = THE PAGE'S APP, kind, key)`: ONE OF TWO byte strings, kind 1 with the vault's plain key
    for that app under `enc`, or kind 2 with its extended key under `enc`.
  - THE KEYS ARE THE VAULT'S OWN ANSWER. A new store on `ConsentStores`, `ownKeys(user, app)`, asks the vault
    (`ks/account-keys`, `ks/app-pub`, `ks/app-xpub`; `host/app-keys.ts` `ownKeysOf`). No check takes a key on the adding frame's word. Where the vault cannot be
    asked the check answers the kind that sends the person to unlock (`vault-locked`), not a plain refusal.
  - anything else that ends the transaction and is a `key-roots` action (a second row, another app's, a key
    under another label, the wrong order) is a refusal.
- `Checked.actions` STAYS THE WHOLE LIST, suffix included, so `whyNotSigned` compares the suffix too where the
  bytes leave. A transaction that is all suffix is refused (`published >= actions.length`).
- Refused with a suffix: `confirm`; the network's terminal page. From the dock as from the app's own page (the
  app is the channel's).
- `rest` holds no action of `key-roots` (the branches already refuse it: denied).
- THE VAULT ROUNDS, as the code is: the first check's `ownKeys` is asked through the frame that owns
  `request.channel`, not `frames[0]` as `appKeys` is today (`remote.ts:234-241`: a frame of another page may go
  mid-ask). The third check runs EVERY round of `hostSubmit` under the transaction lock
  (`supervisor.ts:1480-1509`), where the vault cannot be waited for: `hostSubmit` asks the vault ONCE, before
  the first round and outside the lock, and every round's check compares with that one answer.
- WHAT THE VAULT IS ASKED, AND WHEN. Each check asks it LAST, only for a transaction that every other rule of
  its branch has passed, and asks three things (`ks/account-keys`, `ks/app-pub`, `ks/app-xpub`). Three checks
  and the appender's own read (before, and once after the receipt): about fifteen vault messages for a
  transaction that carries a suffix. THAT HAPPENS ONCE AN APP AND AN ACCOUNT ON A DEVICE (and once for the
  account's row): afterwards the device's mark says `same` and no transaction asks the vault or reads a row for
  a day.
- A VAULT THAT CANNOT SAY THE KEYS NEVER COSTS THE PERSON THEIR TRANSACTION. The appender appends ONLY after
  its OWN read of the vault, in this browser, now, gave the keys; for any other answer (`locked`; `not-here`,
  which is what a browser that keeps the vault's storage apart from the page answers, Safari; `unavailable`)
  NOTHING is appended and the transaction goes out as it was (tested for each). The checks pass the vault's code
  through: only `locked` answers `vault-locked` ("open it with your passkey"); every other code is a plain
  `publication:` refusal, since unlocking cures none. A refusal of the supervisor's round is SHOWN, not retried;
  with the rule above it can only arise where the vault was locked or lost between the host's read and the
  signing. REAL SAFARI IS UNDETERMINED: this is read from the code and tested with a vault that answers
  `not-here`; no Safari has run it.
- `DENIED` is unchanged. The suffix is not "an action of key-roots allowed"; it is a shape.

### What happens to the person's transaction

- BEFORE APPENDING the host reads the rows (one pql query: the account's row, the app's rows) and asks the vault.
  Row there with this key: nothing is appended, remembered `same`. Another key: nothing, `other-passkey`
  (or `other-kind`). So no paid action that does nothing rides, but for the race. The read or the vault does not answer:
  nothing is appended and it stays pending. A locked vault is no new failure: the vault that must answer is the
  vault that must sign the transaction.
- THE RACE that is left (another device publishes between the read and the block) cannot fail the transaction:
  the service's action does nothing then.
- WHAT CAN FAIL BECAUSE OF THE SUFFIX: the chain can refuse the whole transaction for the added action (its two
  refusal kinds, as `host/publications.ts` reads them: `chain` and `out-of-fuel`). So:
  a suffix that was in a transaction that FAILED, for whatever reason, is marked `failed` in the device store
  and not appended again for a day (a host in a SharedWorker outlives its pages, so "until the page is loaded
  again" would mean nothing). One publication can cost a person one failed transaction a day, at worst, and
  their retry goes without it. NOT YET KNOWN, to be found on a chain: whether a failed transaction is billed.
- THE PERSON'S TRANSACTION FAILS (for its own reasons or that one): the publication STAYS PENDING. Nothing is
  sent a second time by the host (`hostSubmit` sends one transaction for one request, and that stays).
- IT APPLIES: the host reads the rows ONCE after the receipt's block (the floor it already keeps) and marks each
  entry by what the row HOLDS, never by the receipt: the action may have done nothing.
- THE ROW HOLDS ANOTHER KEY THAN THIS VAULT MAKES. The transaction succeeded and nothing was written; that must
  not pass in silence. It is found at that read, and at the read before appending on any later page:
  - the plugin is told: `app_publish` answers `other-passkey`, and `app_decap` with that key as `expected` fails
    with the kind `other-passkey`, as today;
  - the host remembers `other` for a day (as the roots marker does) and tells every open page's dock, which shows
    it where the account is shown; HOME'S ACCOUNT PANEL says it in full, per row (the account's, and each app's):
    "The keys published for your account were not made with this device's passkey. People who write to you
    privately seal to those keys, so private messages cannot be read on this device. Sign in with the passkey
    you first used on this network. If you have only ever had one passkey, someone else has acted as your
    account: change your account's key now." The panel reads it through the same host door as its press; it
    offers no replacement until question 9 is answered (a remove of an app's row is the account's own to send).
  - nothing is retried: a different key is not pending.
- WHO PAYS: the person. The fuel of one or two small actions in a transaction they were sending anyway, and the
  storage of the rows (about 100 bytes each).
  THE APP'S FUEL BUDGET (the owner's, being built by the peer in the consent check: an installed app's first
  transaction needs Home's approval, and its budget and rate are enforced there): the trailing publish action
  rides the app's transaction and COUNTS AGAINST THAT APP'S BUDGET. It is kept to the one small action (two with
  the remainder case's `publishAccount`), once an app.
- WHAT A READER STILL LEARNS (stated limits): a reader that polls `keysOf` (64 accounts, any app, no rate limit
  of its own) learns when an account first used an app to within its interval, and the row lands in the block
  of the app's own action; the `Account` row's appearance says when an account first transacted. No label is
  published: a row says an app and a kind and no more.

### The Account row at creation

Ruled (question 10): section 6B. What is left for this pending path is the REMAINDER: an account made any other
way (a service's or a CLI's direct `auth-sig::newAccount`, `invite::createAccount` with its one key), and every
account that existed before this shipped.

### Until it is published

- No `AppKey` row for the app, an `Account` row: first contact covers it (section 5).
- NO `Account` ROW (the account has made no transaction since this shipped): `keysOf` answers `no-account`, and
  the account cannot be written to first, in any app. What the sender sees is the app's to word; the state means:
  "<name> cannot receive private messages yet. They can after the next thing they do on this network." The app
  holds or refuses the message as it does today for an account with no roots.

### A publication that cannot wait

Done alone ONLY when the person said so. Two forms, one built:

- NOT BUILT, AND THE ONE PRESS THERE WAS IS GONE (2026-12-13): a press in Home's account panel that sends what
  is pending in a transaction of its own. The panel had such a row for the two older roots ("Publish my older
  key roots"); it was removed when `set` began to ride (above), so that there is one way and not two. If a
  person's wish to publish NOW is ever built, it sends what the suffix would have carried and nothing else.
- NOT BUILT until an app needs it: a plugin's request that cannot wait. Then the supervisor's own question,
  once an account a device, on the supervisor's own surface (never drawn by the page):
  "Let apps publish your public keys right away? Each time, a small transaction is sent from your account by
  itself and uses a little of your fuel. If you say no, your keys are published with the next thing you do in
  that app, and until then people can still write to you." [Allow] [Not now]. The answer is kept in the
  account's settings; `Not now` is asked again no sooner than a month later.

### The terminal

psicl assembles and signs its own transactions (`rust/psicl/src/driver.rs`), with no `consent.ts`. The same rule
belongs there (the suffix, the read before, pending kept in the session) and is built with the terminal's step,
not with milestone 3.

## 6B. The account's init keys: handed over at creation

THE OWNER'S RULING (2026-12-13, to the coordinator, on question 10): "Yes.. and invite acceptance too.. you give
it the init keys you need on your account."

ONE NOTION: the account's INIT KEYS are the public keys a new account hands over when it is made. Today: owner
and active (to `auth-sig`). Now also the first-contact extended public key, which ends in `key-roots`. A new
account is then reachable from its first block and never needs a publication of its own for the `Account` row.

### The record that stays

```
InitKeys { suite: u8, first_contact: Vec<u8> }        pssz, an ordinary (extensible) record
```

`suite` is 2. `first_contact` is exactly 65 bytes (a compressed point, then the 32-byte chain code); `key-roots`
checks the length and that it is a point. `auth-sig` does not look inside: it passes the record on.

A STATEMENT KEY, if the owner chooses one (section 9), is ONE TRAILING MEMBER, `statement: Option<Vec<u8>>`.
Checked with psio on this branch: the later record with `None` packs to the same bytes as today's; today's bytes
read as the later record with `None`; a later record with a key reads as today's record. Nothing that exists
changes its layout.

THE VECTOR (the first case of `rust/psibase_app_keys/vectors/app-keys.json`: chain `08..08`, `alice`):

```
first_contact    03ef766a964d4744e1311fc4230eeb3cd36f4634b5a2ad36a3e830239fbbb619b5
                 5a3eb9ea4645ff56fe738b84aeadea0a83471b33a88dba4b8156a73e3eeac139
InitKeys (74)    05000000 02 05000000 <first_contact>
                 (the fixed part's size; suite; first_contact's offset from the fixed part's start; the 65
                 bytes, no length before them)
initAccount(alice, init) arguments (90)
                 0c000000 00b82a1b83aedf04 0c000000 <the 74 bytes>
```

### The call chain: the keys ride the creation call

`auth-sig::newAccount(name, owner, active, init: Option<InitKeys>)`, reached by ONE path: THE INVITE.

THE OWNER'S DIRECTION (2026-12-13, first-hand to the peer; issue 2532): every user comes in through the invite
path. After the provider login the sign-up service only makes an invite as the operator's account (with the
operator's gift and fuel) and the person accepts it like any invite. The sponsor's creation transaction
(`XSignup.cpp` `creationActions`: `auth-sig::newAccount` then `genesis::welcome`) GOES, in the peer's design; it is
not kept beside this, and nothing here builds on it or adds `init` to it.

- `Vault/ui/src/passkey/page.ts` (`via`: the invite's page asked; the passkey is made at 548, the keys told at
  617) -> `Invite/ui/src/accept.ts` `create` (303) -> the invite query service's
  `creation(account, owner, ownerSeq, active, activeSeq)` (query-service/src/lib.rs:455) -> one action,
  `invite::newAccount(newAccount, owner, active)`, sent by the credential sender and signed with the invite's key
  -> `Invite.cpp:397` -> `auth-sig::newAccount` (the invite service is the SENDER of that call. The account's
  recovery partner is THE INVITER, not the invite service: `newAccount` is being given the partner explicitly, by
  the peer, in the same edit that adds `init`. Nothing of `key-roots` reads the partner).
  CHANGE: `creation` and `invite::newAccount` gain `init` and pass it on.
  `invite::createAccount(name, key)` (one key, no passkey behind it) is left as it is.

INSIDE `auth-sig::newAccount`, and only after `accounts::newAccount(name, auth-sig, RequireNew)` has succeeded
(it aborts on a name that exists): with `init` present it calls `key-roots::initAccount(name, init)`. (The
accounts/auth-sig side, C++ and Rust, is built by the peer that owns them.)

`init` IS OPTIONAL. Present: auth-sig calls `key-roots`, and the creation ABORTS if `key-roots` is not installed
or refuses. Absent: no call, no row. The vault's passkey sign-up and its invite path ALWAYS send it. A trailing
optional argument that is `None` is packed by leaving it out (checked), so every existing caller's packed bytes
read as `init = None`: chain tests and service accounts that create through `auth-sig` need no change to what
they send. What changes in source: `AuthSig.hpp` / `AuthSig.cpp` / `service-rs`, `rust/psibase/src/services/
auth_sig.rs` (the wrapper), `Invite.cpp` / `Invite.hpp` / `rust/psibase/src/services/invite.rs`,
the invite query service, `accept.ts`, `page.ts`; callers that pass three arguments positionally in
C++ (`AuthSig-test.cpp`, `AuthSig-control-test.cpp`, `XSignup-test.cpp`, `Invite-test.cpp`, `XKeys-test.cpp`,
`Transact-test.cpp`, `test_guest.cpp`, `test_verifier_keys.cpp`, `DefaultTestChain.cpp`, `AuthRecover`) compile
unchanged if the new parameter has a default, and get no row.

### Why key-roots accepts the write, exactly

`initAccount(account, init)` writes the `Account` row (version 1) when BOTH:

1. `get_sender()` IS THE `auth-sig` SERVICE; and
2. there is no `Account` row for the account.

Nothing else can call it. "Created in this action" holds BY CONSTRUCTION: auth-sig calls it at one place, after
the account was made in that same action. No query, and nothing rests on a service's memory. It ABORTS otherwise,
and on a wrong suite, a length that is not 65, or a key that is no point; the creation aborts with it, which is
right here (nothing of an existing person's is taken down). No existing account can be given keys by it: auth-sig
never calls it for one.

WHAT THE CREATOR IS TRUSTED WITH, plainly: the invite's page could hand over another
first-contact key than the vault told it. That is a NEW AND QUIET trust: a wrong active key shows at once (the
person cannot sign in), a wrong first-contact key leaves the account working while strangers' first messages
are sealed to somebody else's key. What answers it: the account's first host reads the row after sign-up and
compares it with its vault's own answer; another key is told to the person in the dock and Home's account panel
(section 6A). It cannot be replaced by the account until question 3 is answered.

### Packaging

`key-roots` becomes something a system service calls. It must be in every package set in which passkey sign-up
exists (it is in Dev, Prod and Priv). TestDefault does not install it: there `init` is absent and nothing is
called.

### Accounts made any other way

Another auth service, `accounts::newAccount` directly, `auth-sig::newAccount` without `init`,
`invite::createAccount`, and every account that existed before: no row at creation. The `Account` row is the
remainder case of section 6A: pending, and it rides the account's first transaction. `keysOf` answers
`no-account` until then.

### Tests

- `key-roots` (chain): `initAccount` sent by `auth-sig` with no row writes it; refused: any other sender (an
  account for itself, the sponsor, `invite`); a second time; a wrong suite, 64 or 66 bytes, a key that is no
  point. The vector above, byte for byte, both as the record and as the arguments.
- `auth-sig` (the peer's): `newAccount` with `init` leaves the row in the same block; without, none; with `init`
  on a chain without `key-roots`, no account; on an existing name, nothing changes.
- Invite: `newAccount` with `init` writes the
  row; a bad `init` creates nothing and the invite is not counted.
- Vault: the `init` the page tells equals what `ks/account-keys` answers for the account after sign-in.
- Host: an account whose row was written at creation has nothing pending at its first sign-in; a row that holds
  another key than the vault's is told.

## 6C. The live ask (the owner's ruling, 2026-12-13; BUILT in part 7: carried in messages; the live carrier is not)

THE OWNER, about the bundled publication of 6A: "this whole design seems flaky to me... lets establish a backup
pattern, a peer can always contact you over webrtc and ask for the key". So a published row stops being the only
way to learn a key: a reader that finds no row, or a row that does not work, ASKS THE ACCOUNT ITSELF while it is
online. The second half of this section lists what of 6A that lets us delete.

### The channel as it is today (read from the code, not assumed)

- There is ONE peer channel and it is the dock's: each signed-in account's dock (Home, `ui/src/peer.ts`,
  `intro-link.ts`) holds the account's one WebSocket to the introducer of its provider's node (the node-local
  service `x-intro`). An app's page reaches it only through the dock (`dock.peer`, common-lib `dock.ts`). An
  address is (account, app label); the dock says which app a blob is from by the frame it made for it. A blob is
  at most 4096 bytes. WebRTC is what an app (Chat) sets up OVER it: the introducer carries the offer and the
  answer. No outside STUN or TURN is asked today (`ICE_SERVERS_LIVE` is false).
- HOW AN ACCOUNT IS AUTHENTICATED ON IT: BY THE NODE'S WORD AND NOTHING ELSE. The supervisor's frame asks
  `x-intro/ticket` with the account's login token (`host/intro-ticket.ts`; the token never reaches a page); the
  ticket opens one socket within half a minute; the node then stamps `from` on every delivery
  (`intro-wire.ts` `delivery { from, app, kind, data }`). Nothing in a delivery is signed by the sender. So the
  channel is bound to "whoever holds a login token of that account AT THAT NODE", as that node says it.
- THEREFORE THE CHANNEL DOES NOT AUTHENTICATE A KEY. A WebRTC connection made over it (DTLS fingerprints in an
  offer and an answer the node relayed) is no better: the relaying node could have put its own fingerprints in.
  The relaying node would be the root of trust for every key learned this way, which is exactly what sealing is
  there to avoid. An answer is NEVER used because it came over the channel "from" an account, and never because
  the peer claims an account.
- Who may reach an account on it, today (`peer.ts`): a contact; the account's own devices; an account it sent
  to in the last two minutes; and anybody else as a REQUEST, 3 an hour a sender and 20 an hour in all. "Are you
  there" is answered only to contacts.

### 1. The ask

- A new KIND of the introducer's blob, beside `blob`, `ask` and `here` (`intro-wire.ts` `KIND`): `key-ask` and
  `key-answer`. They are THE DOCK'S, not an app's: no app's page is handed one and no page can send one (the
  dock makes them only for its own supervisor frame's request, as it does a ticket). No second transport.
- The request: `{ app, eph[33] }` to (account, a label of the dock's own), where `eph` is the asker's one-time
  public key (2, below). It asks "your key for app X".
- ANSWERED BY THE HOST FROM THE VAULT, never by the app's page: the answering dock passes the request to its
  supervisor frame on its own channel (the door `key-rows` uses), and the frame asks the vault's frame. The
  answer holds what a row would hold: the kind and the key (2).
- NO PROMPT: these are public keys that any signed-in account may read once they are rows. Answered under no
  new grant: to whoever may already reach the person on the channel (the list above).
- (b) THE ASKER IS NOT AUTHENTICATED, and need not be: the answer is a public key, the same for everybody, so
  nothing is protected by knowing who asks, and binding the asker would need the asker to have an `Account` row
  and a second exchange. THE RATE LIMIT IS PER CHANNEL: by the sender the node names (a non-contact's ask is one
  of its 3 requests an hour, 20 an hour from all non-contacts) and, whatever the node says, the vault is asked
  no more often than the HOST's bounds allow (as built, part 7: once a (sender, app) a minute, 6 an hour a
  (sender, app), 60 an hour an app; they are the host's `AskBounds`, not the vault's); the rest are dropped in
  silence. A lying node can spend that budget and no more.
- WHAT IT REVEALS, plainly: (i) PRESENCE: an answer says the account is online on some device now, to anybody
  the gate lets through; for a non-contact that is more than "are you there" says today (contacts only).
  (ii) WHICH APPS A PERSON HAS A KEY FOR: any signed-in account can learn it by asking, app by app; with no
  prompt and only a rate limit that is the same exposure as the rows. To decide (open 1): whether non-contacts
  are answered at all.

### 2. Binding: only the holder of the account's PUBLISHED ENCRYPTION KEY can answer (the owner, 2026-12-13)

THE OWNER, to the peer: "you could also use the encryption key published on the account vs the signing key to
authenticate". So there is NO new signed form: the active key signs nothing but transactions, no statement key
is used, and the answer is deniable. (The first draft of this section, an answer signed by the active key, is
withdrawn.)

- (a) WHICH KEY. The account's `Account` row holds its first-contact EXTENDED public key (65 bytes; written at
  creation by `initAccount`, 6B). The key that answers an ask is ONE CHILD OF IT WITH A PATH OF ITS OWN:

      ask key = CKDpub(CKDpub(CKDpub(CKDpub(first-contact, 0x0061736b), 0), 0), 0)        ("ask", 0, 0, 0)

  FOUR steps, where every app's first-contact child is at three (`child_path`): so it is no app's key and no
  ancestor of an app's key, and one key is never used for two purposes. Anybody computes its public half from
  the row alone; only the account's vault has its private half (it derives it from the first-contact private
  key, which never leaves it).
  VECTOR (`rust/psibase_app_keys/tests/ask_key.rs`; alice on the chain `08..08`, `vectors/app-keys.json`):
  first-contact `03ef766a…c139` gives the ask key
  `020688bbfa11c2aab3a7e19af1af013e6509c9eb187d4749b4f15b3d618e9f6726`.
- THE EXCHANGE, with the suite and primitives `psibase_app_keys` already has (`encapsulate`, `decapsulate`,
  `box_seal`, `box_open`; nothing new):
  1. The asker's HOST reads the `Account` row from the node and notes the block; computes the ask key; makes a
     one-time secret `e`; `(eph, s) = encapsulate(ask key, scope(chain, account, key-roots), context, e)`.
  2. It sends `{ app, nonce[16], eph[33] }`.
  3. The answering vault derives the ask private key, `s = decapsulate(...)`, and answers
     `box_seal(s, context, u8(kind) || key)`, where kind and key are ITS OWN derived values (1 plain, 2
     extended: the app's key under `enc`; the kind is the one the app declared on that device; AS BUILT
     (part 7) it is never guessed: where the device does not know the kind, no answer is made).
  4. The asker's host opens it with `s`. It opens only if whoever sealed it holds the ask private key.
  `context = "psibase/key-ask/v1" || app u64le || nonce[16] || u8(kind)` (THE KIND ADDED WHEN IT WAS BUILT, part
  7: one secret must never seal two texts), in the scope (chain, the ACCOUNT ASKED, key-roots):
  the app asked about, the chain, the account and THIS ASK's own random value are bound, and the KEM binds the
  asker's one-time key and the ask key themselves. A fresh `s` an ask: an old answer opens nothing (6.2).
- STATIC-EPHEMERAL, CHOSEN, and why not ephemeral-ephemeral plus static: forward secrecy protects what was
  SAID, and what is said here is a public key. What is needed is that only the account can answer, which the
  static key gives in one message each way. The second form costs another exchange and buys nothing.
- WHAT THIS ADDS TO THE VAULT'S INTERFACE (as first written; BUILT AS THREE, part 7: the asker's two became
  the vault's when the one-time secret became derived, 6.2): ONE operation, `ks/key-answer { account, app, eph }`, answering the
  sealed bytes. The vault seals ONLY ITS OWN DERIVED VALUES: no caller's bytes are sealed or signed, the
  context is the vault's, `eph` is checked to be a point of the curve. It is not a transaction and costs no
  fuel. Only the supervisor's own `host` asks it; no plugin call reaches it. (What an attacker gets by sending
  chosen points: a box of a known public value under a key derived from a static Diffie-Hellman result through
  the KDF; the key is used for nothing else.)
- DENIABLE: the asker knows `s` and could have made the answer itself; it proves nothing to a third party.
- THE ROOT OF TRUST: the chain's `Account` row. The introducer carries bytes and can drop them; it cannot
  answer. Never trusted: the channel's `from`, a peer's claim, the statement key.
- (c) AN ACCOUNT WITH NO `Account` ROW CANNOT BE BOUND: there is nothing to check an answer against. It is
  answered `no-keys` by the lookup, NO LIVE ASK IS MADE, and there is no active-key exception. SO THE `Account`
  ROW IS THE ONE THING THAT MUST BE ON CHAIN: init at the invite for every new account (6B); for an account from
  before that, the person's press or the one opportunistic append (5).
- (d) REMEMBERED PER DEVICE (the host's tables, under `key-roots`):
  `(account, app) -> { kind, key, firstContact, block, at }`: the answer, THE `Account` ROW IT WAS VERIFIED
  UNDER and the block that row was read at. A ROW THAT CHANGES BETWEEN ASKS IS SHOWN, NOT ADOPTED (3).

### 3. Lookup: one function for every reader

`keyOf(account, app)`: the ONE way a plugin learns a key (the coordinator, 2026-12-13). In the order the owner's
answer gives (part 5):

1. The `Account` row, read from the node with its block. NONE: `no-keys` ("cannot be written to privately yet"),
   and nothing else is tried.
2. THE APP'S ROW, IF PUBLISHED (`keysOf`): its key, plain or extended. Readable offline, privately derived.
3. NO APP ROW: THE APP'S CHILD OF THE FIRST-CONTACT KEY (section 5), computed from the `Account` row. This
   needs nobody online and no row. Used until 2 or 4 gives the app's own key.
4. NO APP ROW, AND AN ANSWER REMEMBERED on this device for (account, app), verified under THIS `Account` row
   (6.2: the ask rides in a message, the answer in the reply): the app's privately derived key, used instead of
   3. THE BACKUP BESIDE THE ROWS: it moves a conversation off the first-contact child where the row has not
   been published yet (the person made no transaction in the app), or could not be.

BUILT (398649170b, 31ced159c3 and the commit after): branches 2 and 3, in the directory's own client plugin
(`key_of(account, app)`, `KeyRoots/client-plugin`), not in the host: the plugin runs in both hosts, its two
tables are the device's, and it links the library. The app's published row where there is one (plain; or
extended, sealed to a child), else the first-contact child. The keys it used are remembered (the account's;
the app's row) with the block each was first read at; another is answered `changed` with NO key.

WHO IS ANSWERED (2026-12-26): an app's plugin or view ABOUT ITS OWN APP (`app` is the app that calls, as for
`key_reply`), and the directory's own view about any. Another app's plugin is refused before the node or a table
is read: it learns nothing of what this device holds for the app, and makes it remember nothing there
(`asked_about`; `client-plugin/tests/host.rs`). The same holds for `review_key`. And since the account's key is
remembered once for every app, an app's plugin or view is answered `block` 0 and no `was` (it is told `changed`,
and which key changed): the block a key was first read at and the key used before are answered to the directory's
own view alone.

WHO SHOWS A CHANGED KEY, AND WHAT THE PERSON SEES:

- IN THE BROWSER: the app that asked is told `changed` and can only say so ("their key has changed: open your
  account's panel"). THE ACCOUNT'S PANEL IN THE DOCK lists "Keys that changed": whose, in which app, the
  sentence above, both fingerprints, and ONE PRESS, "Use the new key". Not pressing is "do not": the row
  stays, and nothing is sealed to that account (in that app, for an app's row) from this device. The dock
  asks the directory's plugin as its view (`changed_keys`, `adopt_key`), which answers that view alone: no
  app's plugin can list or adopt. `adopt_key` names the fingerprint the person was shown, and adopts only if
  the chain still holds that key.
- IN THE TERMINAL: `review_key(account, app)` asks the client's own question (the first choice changes
  nothing, so `--yes` adopts nothing). It is asked by the app's own plugin or view (`app` is the app that
  calls) and by the directory's own view, which a person's own call in a terminal is sent as; nobody else has
  the person asked, so no question is put in another app's name.
- THE BROWSER HOST STILL DECLINES EVERY `ask` (`host.ts`): `review_key` called there fails with the host's
  refusal and adopts nothing. The panel is the browser's surface.
- NOT WALKED: no test drives the dock's list against a real changed key (it needs a second passkey on one
  account). The plugin's decisions are unit-tested against the vault's vectors; the list's code is not.

WHAT DISAGREES, AND WHAT THE READER DOES:

- THE `Account` ROW IS NOT THE ONE REMEMBERED (it was removed and published again, by another passkey or by
  somebody else holding the account). NOT ADOPTED IN SILENCE: this is the shape of an attack as much as of a
  person's new passkey. The reader's person is shown it, in the host's words, in the app: "<name>'s key has
  changed since you last wrote to them. This happens when they start again with another passkey; it also
  happens when someone else controls their account." with the two fingerprints and two presses (use the new
  key; do not). MEANWHILE THE READER SEALS TO NEITHER.
- A LIVE ANSWER THAT DIFFERS FROM THE APP'S ROW, both under the same `Account` row: the same sentence about
  that app, and the reader seals to neither until the person chooses. (No "provably replaced" exception is
  proposed any more: with no signature there is no proof of a replacement to read from the chain.)
- A box that does not open, where nothing above differs: the app's matter, as today.

### 4. The honest limit

The live channel works only while the other account is ONLINE AND REACHABLE by the asker (the gate above, the
introducer up; another provider's node is not built, `intro-ticket.ts`). Nothing depends on it: a reader
writes to somebody offline under the app's row or, with none, the first-contact child, and the ask rides in
the message (6.2). An account with no `Account` row is out of reach either way, online or not.

### 5. THE ROWS STAY (the owner's answer, 2026-12-13); the ask is the backup BESIDE them

THE OWNER, first-hand to the peer: "we keep the per app key rows... that is independent... what we do is get
the mail data off of the chain". So the simplification first proposed here (no app rows; every app's key the
public child) IS WITHDRAWN, and so is the peer's "delete, do not keep beside". NOTHING IS DELETED:
`app_publish(kind)`, the kinds, the `publishAppKey` half of the consent suffix, the `AppKey` table and its
actions and queries all remain, with their publication path (6A).

HOW AN APP'S KEY IS HAD, in `keyOf`'s order (part 3):

- (i) THE APP'S ROW, where published: the privately derived key, readable offline. The normal state of an app
  a person has made one transaction in.
- (ii) THE PUBLIC CHILD of the first-contact key, from the `Account` row alone, where there is no app row yet.
- (iii) THE ANSWER TO AN ASK (6.2), remembered: the privately derived key where there is no row yet. It moves
  a conversation off (ii) without waiting for the person's next transaction in the app.

A ROW AND AN ANSWER THAT DIFFER ARE SHOWN, NOT ADOPTED (part 3), and the reader seals to neither meanwhile.

WHAT (ii) COSTS, stated once more (section 5, and 6.1 below): the first-contact private key and all its
children stand or fall together. With the rows kept, (ii) is what it was accepted as: FIRST CONTACT, used
until the app's row or an answer is there.

STATES, simplified only where it costs nothing (the owner called the design flaky). THE FIRST TWO ROWS ARE
ACCEPTED BY THE REVIEW AND BUILT (`host/publications.ts`), with its guards:

- A FIRST chain refusal of a transaction that carried a row: the ONE transaction that follows goes without it,
  the one after carries it again. IF THAT ONE IS REFUSED BY THE CHAIN TOO, the row is kept off for a day (the
  `failed` mark): two in a row means the suffix may be the cause, and a person's transactions must not fail
  every other time. A refusal before anything was pushed counts for nothing.
- NO BALANCE IS READ BEFORE A ROW IS ADDED: the host asks no service what the account holds or what a
  transaction costs. The guard above bounds what a row can cost the person.
- NOTHING IS READ AFTER THE RECEIPT. The read BEFORE each append compares the row's key with the vault's and
  marks `other` there, so a create-only action is never sent over a different key in silence. THE CASE THIS
  LOSES: another device's key lands between that read and the block; the action then did nothing, no mark was
  written, and THE NEXT TRANSACTION'S READ finds it (until then this device says nothing of that row).


| State on a device (6A) | Proposed | Why it costs nothing |
| --- | --- | --- |
| `failed` for a day, the per-app key for the account row's failure | SHORTEN to "not on the ONE transaction that follows a refused one from that page" (memory only, no table row) | The day was there so that a row that cannot be published does not cost every transaction. With the ask a reader is not waiting on the row: one skipped transaction is enough, and a row the chain keeps refusing is refused each time at the cost of nothing but the suffix |
| the read after the receipt | DROP: `same` is written by the read BEFORE the next append | The publisher learns the row is there at its next transaction; readers never depended on this device's mark |
| `same`, `flying`, `pending` | KEEP | `same` saves a vault ask and a read a transaction; `flying` is one set; `pending` is the app's ask |
| `other` (another passkey's row), its notice and Home's sentence with Remove | KEEP (3b, 3c of the review are built next) | The ask does not cover it: a reader that reads the row seals to a key this device cannot open |
| `removed` (the person's Remove holds) | KEEP | It is the person's word; with the ask a held app is still reachable under its privately derived key, which is said in Home |

### 6. The review's three conditions (psibase-ea, 2026-12-13)

#### 6.1 What falls with the first-contact root, in the owner's own terms

The owner accepted the first-contact root as "only risks this one class of data the first contact data". IF
EVERY APP'S DEFAULT KEY WERE A PUBLIC CHILD OF IT (the proposal withdrawn in part 5), THAT CLASS WOULD NO LONGER BE "first contact data": it is
EVERYTHING SEALED TO A PUBLIC CHILD, IN EVERY APP. And ONE child's private key outside the vault, with the
public `Account` row, gives the whole root (section 5; `what_a_leaked_first_contact_child_costs`). This is the
trade the owner rules on. Two rules keep the class small:

- A CHILD'S PRIVATE KEY HAS NO EXPORT PATH AT ALL: a vault answers decapsulations (the KEM's shared secrets, an
  item each) and public keys, never a private key. CHECKED AGAINST THE CODE TODAY:
  - the browser's vault (`Vault/ui/src/session.ts` `withKey`): the first-contact private key and the child are
    made inside one function, handed to the decapsulation, and wiped; no keystore operation answers either
    (`ks/app-decap` answers secrets; `ks/account-keys`, `ks/app-pub`, `ks/app-xpub`, `ks/child-public` answer
    public keys). HOLDS.
  - the terminal: its hand-off (`hold_roots`) carries the old `enc` and `sig` roots AND M (section 3, built).
    Its vault process holds the material that makes every child and has no method that gives M, an extension
    or a private key out: it answers decapsulations and public keys. HOLDS, by the export-rule test (section
    3). That hand-off is the one place the root itself leaves a browser.
  - no plugin is handed a private key by any call (`app_decap`, `app_pub`, `app_xpub`, `app_sign`). HOLDS.
- AN APP WHOSE DATA SHOULD NOT FALL WITH THAT ROOT USES ITS PRIVATELY DERIVED KEY (`K(E_app, 12 or 13, "enc")`),
  learned by the ask (6.2) and then remembered; the public child is used ONLY UNTIL THE FIRST ANSWER (that is:
  for first contact, the owner's class). What was sealed to the child before the move stays in that class
  unless the app seals it again.

WHICH APP TAKES WHICH (proposed; the consumers are on other branches and are not touched from here):

| App | Sealed to oneself | Sealed to another account |
| --- | --- | --- |
| Chat | — | PRIVATE key: the public child for the first message(s) to somebody, moved at their first answer (6.2). Rooms: children of the room owner's PRIVATE extended key, learned the same way |
| Mail | — | The same rule. Mail is where the child lasts longest: a receiver who never answers is written to under the child for as long as that is so, and that is said in the app ("not yet moved") |
| KeyNotes | PRIVATE plain key (`app_pub("enc")`; needs no row and no ask) | the walk's test of both: child first, moved at the answer |
| x-files | PRIVATE key (a person's own files; no row, no ask) | a share to another account follows Chat's rule. (Its sessions and roots are SIGNED, section 9: not this) |

So: sealing to ONESELF never touches the first-contact root in any app, and the root's class is "what somebody
sent me before my app first answered them".

#### 6.2 The offline rule, and how the move is signalled

WHEN THE RECEIVER IS OFFLINE AND NO PRIVATE KEY IS REMEMBERED, THE SENDER SEALS TO THE PUBLIC CHILD: it never
waits and never fails (the receiver's vault opens both kinds). The receiver's app MOVES THE CONVERSATION TO THE
PRIVATE KEY AT ITS NEXT ANSWER. Proposed, with nothing new in the cryptography:

- THE ASK RIDES IN THE MESSAGE; THE ANSWER RIDES IN THE REPLY. The exchange of part 2 needs one message each
  way and no live channel: the sender's host puts the ask (`eph`, 33 bytes) beside the box it seals to the
  public child; the receiver's host, when the receiver's app next writes back, puts the vault's sealed answer
  (`box_seal(s, context, u8(kind) || key)`, 50 or 82 bytes) beside the reply. The live channel (part 1) is
  then only a faster carrier of the same two values, for when both are online.
- THE SIGNAL IS THE KIND OF KEY A BOX WAS SEALED TO, which every box's reader already names to open it
  (`AppKey::first_contact` or the app's own): (i) a box that opens under the first-contact child tells the
  receiver's side that this sender has not moved: its next reply carries the answer; (ii) the sender's host
  verifies the answer under the `Account` row it remembers, remembers the private key, and `keyOf` answers it
  from then on; (iii) the first box that opens under the app's own key tells the receiver's side the move is
  done: no further answers are attached. Nothing is acknowledged, and a lost reply only means the next one
  carries the answer again.
- THE ASKER'S ONE-TIME SECRET IS NOT STORED, AND IS OF ONE ASK ALONE (the review's condition): every ask has
  16 RANDOM BYTES OF ITS OWN (`nonce`), carried in the clear beside `eph`, and the asker's vault derives

      e = Extension(asker's M, key-roots).secret("psibase/key-ask/v1" || receiver u64le || app u64le || nonce)

  (`Extension::secret`, the library's; the chain and the asker's account are in the extension). So two asks
  never share a secret, and no SECRET is kept to be stolen. AS BUILT (part 7) AN ANSWER IS OPENED PER DEVICE:
  only on the device that made the ask it names, however much later it arrives. The vault of another device
  of the asker's could open it (the secret comes from the master and the answer's own nonce), but the key
  directory's plugin takes an answer to the vault only where ITS OWN device row `Ask` names it, and the host
  and the broker want that ask as an argument; so another device of the asker's drops it and rides its own
  ask. (A LATER OPTION, not built: let any device's vault open an answer by its nonce alone. It would need the
  "was this asked for" check to move from the plugin's row into the vault's derivation.) THE ANSWER NAMES THE ASK IT ANSWERS: it is `nonce[16] || box`, and the box's context holds the
  same nonce, so AN OLD ANSWER CANNOT BE REPLAYED FOR A NEW ASK: it does not open under the new ask's secret.
  (Two operations on the asker's side: make the ask, open the answer. Both answer public values. The contexts
  that begin `psibase/` are the platform's: an `app_secret` call, if one is ever built, refuses them.)
  VECTOR (`rust/psibase_app_keys/tests/ask_key.rs` `an_ask_and_its_answer`; alice asks for bob's key in chat,
  nonce 16 bytes of `5a`): `e = eeabd394…79fb`; bob's ask key
  `03e2dd8eeb65d7f1d7db13019b28ec9f73e1a9ad813286b0d4ef0373bf3e17b8ee`; `eph =
  032be02e9abc3f596a5c0e46d32d52ebd224175235f8d92450b1ff24591e9603e6`; the box of (kind 1, bob's plain key)
  `70e08b90…3f40` (50 bytes; it was `d295fcc9…eb28` before the kind went into the context, part 7). The test also shows that the answer opens for no other nonce and no other app,
  and that a box made without the ask key's private half does not open.
- AN ANSWER IS ATTACHED ONLY TO A REPLY THE PERSON IS SENDING to that same account in that same app (the
  review's condition). NEVER a transaction or a message made to carry it: nothing is sent that the person did
  not send. A RECEIVER WHO NEVER REPLIES STAYS ON THE PUBLIC CHILD, and THAT IS THE ACCEPTED END STATE FOR
  ONE-WAY MAIL: what is sent to somebody who never writes back is first-contact data, the class the owner
  accepted for that root.
- BOTH APIS STAY THE HOST'S: `keyOf(account)` says which key to seal to now and gives the ask to attach;
  a second call hands the host what arrived beside a reply. An app carries two opaque byte strings and decides
  nothing.

#### 6.3 The delete list: WITHDRAWN (the owner's answer, part 5)

Nothing of the app rows or their publication path is deleted. The consent suffix keeps its two shapes
(`publishAccount`, then `publishAppKey`). What is proposed instead is the table of STATES in part 5.

### 7. BUILT: the library and the vault's three operations; and what an app calls (nothing of an app is changed)

**One amendment found while building, to what the review read.** A box's nonce comes from its secret (one box a
secret). As 6.2 stood, the secret of an answer depended on the ask alone. TWO DEVICES OF THE ASKED ACCOUNT on
which the app declared DIFFERENT KINDS (one plain, one extended) would then have sealed two different texts
under one key and nonce, each beside a reply, and whoever saw both could forge an answer to that ask. So THE
KIND OF KEY ANSWERED IS IN THE CONTEXT (`... || nonce || u8(kind)`): each kind has a secret of its own; two
devices that answer with the same kind seal the same text, byte for byte. The kind is not sent in the clear:
the answer's length says it (66 bytes: plain; 98: extended) and the asker's vault opens under that kind's
secret. The ask itself is unchanged (`nonce || eph`, and `eph` is the one-time secret's point alone). The
vector's box changed with it. Tested in both implementations.

**The library** (`rust/psibase_app_keys/src/ask.rs`; the vault's TypeScript `packages/user/Vault/ui/src/ask.ts`
gives the same bytes, checked against the same vectors):

```
ask_key(first_contact) -> [33]                                     anybody, from the row
ask(asker's extension in key-roots, asked, asked's first_contact, app, nonce[16]) -> nonce || eph      49 bytes
answer(asked's master, app, kind, ask) -> nonce || box            66 or 98 bytes; the key is the vault's own, under `enc`
open_answer(asker's extension in key-roots, asked, asked's first_contact, app, answer) -> (kind, key) | NotOpened
```

**The vault** (browser; `keystore.ts`; bytes throughout, each a `Uint8Array`; only Supervisor's `host` asks, as for every `ks/*`):

```
ks/key-ask         { account, to, firstContact, app, nonce }      -> { ask }
ks/key-answer      { account, app, kind, ask }                    -> { answer }
ks/key-answer-open { account, from, firstContact, app, answer }   -> { opened: true, kind, key } | { opened: false }
```

Every value in and out is public. Nothing of the caller's is sealed or signed: `ks/key-answer` seals the kind
and the key THE VAULT derived. Each refuses, before the vault is opened, an app or an account that is not a
name, a row that is not 65 bytes with a point, a nonce that is not 16 bytes, an ask that is not 49, a kind that
is not 1 or 2, an answer that is not 66 or 98. Tests: `ask.test.ts` (the vectors; what does not open),
`app-keys-ops.test.ts` (through the vault's door: both kinds, another app, somebody else's answer, another
row; an app's own request refused; no answer holds a private key, an extension or a master of either account),
and the guard that lists which files may make a private key (`ask.ts` is the one added, called by `session.ts`
alone). Rust: `tests/ask_key.rs` (5).

**THE HOST'S PART, BUILT** (after the landing commit; the second review's N11 is its list of musts).

Three host calls, THE KEY DIRECTORY'S PLUGIN'S ALONE (`rust/psibase_client_plugin/src/host.rs`; the broker
refuses every other caller, `rust/psibase_broker/src/broker.rs` `key_ask_call`; Supervisor's host checks it
again, `host/key-ask.ts` and `host.ts`):

```
key_ask(to, app) -> MadeAsk { ask[49], first_contact[65] }
key_answer(from, app, ask[49]) -> answer (66 or 98 bytes)
key_answer_open(from, app, ask[49], answer) -> OpenedAnswer { opened, kind, key, first_contact }
```

WHAT THE HOST DECIDES, and no caller can:
- THE OTHER ACCOUNT'S PUBLISHED KEY IS READ FROM THE CHAIN BY THE HOST (`firstContactOf`), for the ask and for
  the opening. It is no argument. The plugin is told which key it was, and drops the result where it read
  another itself.
- THE 16 RANDOM BYTES ARE THE HOST'S, fresh for every ask. An answer is taken to the vault only if its first 16
  bytes are those of the ask the plugin says this device made. "THIS DEVICE'S ASK" IS REMEMBERED BY THE KEY
  DIRECTORY'S PLUGIN (its device row `Ask`), not by the host: the broker and the host only compare the two
  arguments the plugin hands over. That is sound because the plugin is the platform's and the three calls are
  its alone.
- THE KIND OF KEY ANSWERED IS NEVER GUESSED, and the plugin does not choose it. It is the kind the app declared
  (`app_publish`) SINCE THIS HOST STARTED; where it has not declared one yet (a browser restart, and the person
  replies before the app's plugin has said its kind), the kind this device's mark says it published
  (`same:<kind>`); where there is neither, NO ANSWER IS MADE (`untold`): nothing rides, the asker stays on the
  child, and the next reply brings the ask again. (Answered as plain, an app of the extended kind would have
  handed the asker a key it does not use, shown there as "key changed".)
- REMOVE HOLDS. For an app whose published key the person removed and holds, NO ANSWER IS MADE: the call fails
  with the kind `key-held`, the plugin puts nothing in the reply, and THE ASKER STAYS ON THE PUBLIC CHILD (which
  always opens), exactly as before the ask existed. Where the device cannot tell whether the key is held, none
  is made either. The hold is checked before anything remembered is said again. THE HOLD HOLDS ONLY ON THE
  DEVICE THAT SAW THE REMOVE (it is that device's mark): ANOTHER DEVICE OF THE ACCOUNT, on which the person
  did not press Remove and whose marks do not say it, STILL ANSWERS an ask for that app.
- AN ANSWER IS MADE ONLY INSIDE A CALL THAT A PAGE OF THAT APP BEGAN: the person is doing something there.
  Never in a chain no page began (a subscription's update, a timer: a message arriving), nor one another app's
  page began. The host cannot see that the person is sending to that very account: that is the app's part
  (below), as it is the app's part not to send what the person did not send.
- HOW OFTEN: THE HOST'S BOUNDS (`AskBounds`, Supervisor's `host/key-ask.ts`), NOT THE VAULT'S: the vault
  operations themselves bound nothing, and are reachable only through this host. An answer already made for
  the same ask and kind, and an answer already opened, are said again from memory. Otherwise the vault is asked
  AT MOST ONCE A (SENDER, APP) A MINUTE, 6 TIMES AN HOUR A (SENDER, APP), AND 60 TIMES AN HOUR AN APP, for
  answering and for opening each (so one sender does not spend an app's hour, and one app does not spend
  another's); the rest is refused, the plugin drops it in silence, and the next message brings it again. In
  memory, for the host's life. THE DOCK'S GATE (who may reach a person on the
  live channel, part 1) is NOT applied here: this carriage is inside messages an app already delivered, and
  which messages reach the person is that app's. It applies when the live carrier is built.
- Nothing but the three public values leaves: the vault's other members are not passed on (tested).

`key_of` AND `key_reply` (`KeyRoots/client-plugin`; the decisions are pure functions of the interface crate:
`decide_answer`, `take_answer`, `held_app`):
- `key_of`'s THIRD BRANCH. Where the app has no published row and this device holds THE ACCOUNT'S OWN ANSWER,
  taken under the account's published key as the chain has it now: the answer's key, of its kind, in the
  child's place. The row comes first where there is one. While the answer is the first-contact child, `KeyOf`
  carries `ask` (the same ask until it is answered: the vault is asked once an account and app), for the app's
  own plugin asking about its own app, about somebody else.
- `key_reply(account, app, ask, answer)`: `app` must be the app whose plugin calls. AN ANSWER is opened only
  where this device made the ask it names, for the published key the chain holds and this device uses, and
  only where those very bytes were not opened before. The key it says: none in use yet, it is used and
  remembered (as a first row is, and counted against what one app makes the device remember); the same key,
  nothing; ANOTHER KEY THAN THE ONE IN USE IS KEPT APART (`DifferingAnswer`), `key_of` answers `changed` (3)
  WITH NO KEY, and the account's panel lists it under "Keys that changed" with both fingerprints. "Use the new
  key" there adopts it; "Dismiss" (`dismiss_key`, the panel's alone, for an answer and never for a key the
  chain holds) does not adopt it and takes it off the list: the key in use is used again, and THE SAME KEY SAID
  AGAIN by that account for that app is not listed again (`DismissedAnswer`: the last one dismissed for an
  account and app). Pressing neither adopts nothing, and nothing is sealed meanwhile. "The key in use" is, in
  order: the app's published row; the answer in use; a row this device remembered that is gone from the chain.
- AN APP'S ROW PUBLISHED AFTER AN ANSWER WAS TAKEN is compared with the answer: the same key, used; another,
  `changed` (2), shown. An answer taken under another published key of the account counts for nothing.
- The device's rows: `Ask` (the ask made), `Answer` (the answer in use, with the published key it was opened
  under and its own bytes), `DifferingAnswer`, `DismissedAnswer`.

**THE CALL SHAPE, AS BUILT, for Chat and Mail. THE APP'S PART IS TO CARRY TWO BYTE STRINGS IT DOES NOT READ.**
(It differs from the shape first proposed here in ONE thing: the app keeps the ASK, not the answer, and hands
it over WHEN THE PERSON SENDS; the answer is made then, never on arrival.)

```
key_of(account, app) -> KeyOf { ..., ask: Option<bytes[49]> }
key_reply(account, app, ask: Option<bytes[49]>, answer: Option<bytes>) -> Option<bytes>
```

SENDING to `to`:
1. `k = key_of(to, app)`; seal to `k.key`. If `k.ask` is there, put it in the envelope's `ask` field.
2. If the app holds an ask that came from `to` (4): `key_reply(to, app, ask = that, answer = None)`. If it
   returns bytes, put them in the envelope's `answer` field. `None`: put nothing (the person holds the app's
   key removed, the vault is locked, it was asked too often, or the call is not one the app's page began).

RECEIVING a message from `from`, after opening it:
3. If the envelope has an `answer`: `key_reply(from, app, ask = None, answer = that)`. Nothing comes back.
4. If it has an `ask`: KEEP IT WITH THE CONVERSATION (the app's own store). It is answered in 2, when the
   person next writes to `from`, and not before.
5. Once a box from `from` opens under the app's own key and carries no ask, forget the kept ask: they have the
   key. Until then every reply carries the answer again; nothing is acknowledged.

WHAT THE ENVELOPE NEEDS: two optional fields, `ask: Option<[u8; 49]>` and `answer: Option<Vec<u8>>` (66 or 98
bytes), packed with the envelope (pssz) as any other member, INSIDE WHAT IS SEALED (they are public; inside
costs nothing and tells an onlooker less). Trailing and optional, so an envelope without them is the bytes it
was.

FOR A ROOM (Chat; children of the room owner's extended key): the same two fields in the first message to the
owner; the app declares the extended kind, the answer's kind is 2 and the key is the owner's extended key, from
which members derive the room's children.

WHAT AN APP MUST NOT DO: read, change or make either value; call `key_reply` with an ask except while the
person is sending to that account; attach an answer to anything the person did not send; send an ask to
anybody but the account `key_of` was asked about; treat an answer as proof of anything to a third party (it is
none: the asker could have made it).

A PLUGIN THAT CALLS `key_of` IS BUILT WITH THE DIRECTORY'S INTERFACE CRATE OF THE SAME COMMIT: `KeyOf` gained
`ask` (and `unremembered` before it).

**KeyNotes does exactly this** (`KeyNotes/plugin-core`: what is sealed is `Body { text, ask, answer }`; the
kept ask is its device row `Asked`). `open_from(from, sealed)` is the opening that knows the sender; the page
has a "From" field for it. (The plugin's `declare(kind)` is on no page: the walk calls it itself, to make an
answer that differs.)

**WALKED** (`forum-build/app-keys/notes/e2e/app-keys-ask.mjs`; two new accounts, two devices, the scratch
chain; in `notes-y`, whose notes are NOT transactions and are carried by hand, as a chat or a mail carries its
own: so neither account ever has a row of the app's). 14 steps and no page error, all pass:
1. each account's key is published by a note to itself in `notes-x`;
2. FIRST CONTACT: alice seals to bob in `notes-y`: to the public child, and an ask rides in the note;
3. bob opens it; nothing is answered on arrival;
4. bob writes back: his vault's answer rides his own reply (with his own ask for her key); he has no row in
   `notes-y`;
5. alice opens the reply; her next note is sealed to bob's OWN KEY in `notes-y`, with no ask;
6. bob opens it (and the first, to the child, still opens); `notes-x` does not open it;
7. `notes-y` on bob's device declares the other kind of key (the walk's own call of the plugin, no press of
   the page's); a minute later (the host's bound) his next reply
   carries that answer;
8. alice opens it: the answer differs from the key she uses; she is told his key changed and NOTHING IS SEALED;
9. her account's panel lists "bob's key in notes-y has changed"; she does not press; it is not adopted, and
   still nothing is sealed;
10. she presses "Dismiss": it is gone from the list, not adopted, and she seals to the key she used before;
11. the same answer comes again in his reply: it is not listed again, and she still seals.

NOT WALKED, tested in units: Remove's hold refusing an answer; the bounds; the kind that is never guessed; an
answer outside a page's call (`host/key-ask.test.ts`); adopting a differing answer by the press, the count of
1024 on asks and answers, an answer nobody asked for, `key_reply`, `key_of` and `review_key` from another app
(`client-plugin/tests/host.rs`: the plugin itself against a played host); an app's row published after an answer
(`tests/ask.rs`).

NOT BUILT:
- THE TERMINAL makes and answers no ask (its vault holds the master since, section 3, but psicl has none of
  the three host calls). `key_of` there answers as before, with no `ask`, and `key_reply` returns nothing.
- The live carrier of part 1 (the introducer's `key-ask` / `key-answer` blobs), and with it the dock's gate.
- Any app but KeyNotes. Chat and Mail are on other branches.
- N12 of the second review ("a context beginning `psibase/` is refused to an app's secret call"): THERE IS NO
  SUCH CALL. No host call hands an app a secret of its extension (`app_secret` exists in neither host; the
  terminal's vault lists it among what it refuses). The rule is to be built with that call if it ever is.

KNOWN LIMITS of what is built:
- An ask names no asker: whoever's ask is answered learns the account's key in the app it names, of the kind
  the app declared. It is a public value, the one a row would hold; Remove's hold is the person's way to
  withhold it.
- A differing answer leaves the list by being adopted, by "Dismiss", or when the account's published key is
  another. A changed ROW has no "keep the one I use" press. One dismissed key is remembered an account and
  app: an account that says two other keys in turn is listed again for each turn (only the account itself can
  make such answers).
- AN ANSWER IS OPENED ONLY ON THE DEVICE THAT MADE ITS ASK (6.2 said any device; corrected there). Each device
  of the asker carries its own ask, and the receiving app keeps the newest one that came, so a device is
  answered only when its ask was the last kept before a reply. Fail safe: the child always opens.
- REMOVE'S HOLD IS ONE DEVICE'S: another device of the account still answers (above).
- Two devices of one account on which an app declared different kinds answer with different keys; the asker
  sees the second as a changed key. (They never seal two texts under one key: part 7's amendment.)
- The bounds are the host's memory, not the vault's: a new host (a browser restart) starts them again.
- THE DOCK'S CONTACT GATE MUST APPLY TO THE LIVE CARRIER WHEN IT IS BUILT (recorded; nothing here applies it).

### Open, for the owner or the coordinator

1. Non-contacts: answered (presence leaks to them), or contacts only.
2. ANSWERED (the owner): the app rows are kept, with their path.
3. ANSWERED (the coordinator): the ask is built after the walk: the vault's operations here; the carriage in
   messages is the apps' part (Chat, Mail), which are given the call's shape.
6. THE TRADE OF 6.1 is settled by 2: no app's data need stay under the first-contact root once its row or an
   answer is there.
7. The table of states in part 5: which of the two proposed simplifications to make.
4. ANSWERED (the coordinator): `keyOf` is the only way a plugin learns a key; consumers on other branches
   (Chat, Mail) move to it.
5. The unauthenticated asker and the per-channel rate limit (1, b).

## 6D. The coordinator's label (DESIGN ONLY, nothing of it is built; TWO WAYS, NEITHER CHOSEN: the owner's)

What asks for it: the hosts' design (`claude/hosts`, `packages/local/XFiles/XFILES.md`, "Inbox and outbox"). An
account's COORDINATOR (Home in a browser, psicl in a terminal) keeps one inbox entry a sender, an outbox folder a
receiver, and gives orders to hosts. It is a role and not an app, and it acts under THE RESERVED LABEL
`psibase/coordinator`, which is no account's name (a name has no `/`), so that the broker, which stamps the
account name of the module that asked, can never produce it for any plugin, Home's included.

What the label needs of this design: (1) keys for it that others find in the chain's state; (2) ONE operation set
in the vault with the label fixed inside; (3) every vault operation that takes an app refusing what is not an
account's name; (4) what the terminal is handed.

THE RULE THAT DECIDES THE FORM (the review, 2026-12-13, on the owner's words that these keys are "for decryption
only"): NO CHILD OF THE FIRST-CONTACT KEY SIGNS. The curve would allow it (secp256k1: a public child computed
with CKDpub verifies an ECDSA signature made with the private child, and nothing new would be published), and it
is REFUSED: it would make the encryption root sign; a key that signs is used far more, by more code, than one
that opens boxes; and one leaked child private key with the published extended key gives the whole first-contact
root. So the two ways below are the two that keep to his words. THIS NOTE DECIDES NEITHER.

### What both ways share

**The label's keys are children of the account's first-contact extended key, at paths of their own.**

```
COORDINATOR = 0x636f6f72 ("coor")
seal  = CKD(first-contact, [COORDINATOR, 1, 0, 0])     others SEAL the top block of a folder to it
pair  = CKD(first-contact, [COORDINATOR, 2, 0, 0])     two accounts' coordinators AGREE under it   (way (a) only)
host  = CKD(first-contact, [COORDINATOR, 3, 0, 0])     an account's coordinator and a host AGREE   (way (a) only)
```

- NOTHING NEW IS PUBLISHED: anybody computes the three public keys from the `Account` row (CKDpub, four steps).
  An account with no `Account` row has no coordinator; the hosts' text already asks that a sender have key roots.
- NO APP'S KEY, AND NO ANCESTOR OF ONE. An app's first-contact child is at THREE steps and its first step is 22
  bits (under 4194304); these are at FOUR and their first step is 1668247410. The same reasoning as the ask key
  (6C: `[0x0061736b, 0, 0, 0]`), which is a sibling of these. Tested
  (`no_step_of_an_apps_child_can_be_the_coordinators_first`).
- ONE KEY A USE: what a box is sealed to, what two accounts agree under and what an account and a host agree
  under are three keys, so that a secret agreed for one use is never the secret of another.
- THEIR PRIVATE HALVES NEVER LEAVE THE VAULT (section 3's export rule covers them: each is a child of the
  first-contact key, and one of them with the row gives the root). No operation answers one, nor a secret agreed
  under `pair` or `host`: what comes out is a box or a yes/no, of a record the vault itself framed.
- THE KEM IS THE ONE THAT EXISTS (`psibase/vault/app-kem/v1`), with the scope's app = `key-roots`' number (the
  label has none, and the KEM refuses 0), and a context that begins `psibase/coordinator/v1`. Contexts beginning
  `psibase/` are to be the platform's (6C). NOT BUILT: no vault refuses an app's `app_decap` for such a context
  today. It is not what keeps an app out (an app's key is another child, so its secret for the same context is
  another secret); it is built with whichever way is taken, as a second bar.
- THE TOP BLOCK'S SEAL is the same in both ways: `seal_to(receiver's seal key, scope (chain, receiver,
  key-roots), context, block, a one-time key)`, opened by the receiver's vault with the private child. Decryption,
  as every other use of this root.

Vectors (`rust/psibase_app_keys/tests/coordinator_key.rs`; alice of `vectors/app-keys.json`, chain `08..08`):

```
seal  03cc941e9fb1922afed626700f709f7cfbac9c90f8567d3bf0d74ba9ebb47fd0a1
pair  038d047121a5b020db8ccd3a171828fb3e71c535775375b41609b1b1111690c300
host  02ba81369d4ad2df0787d30ca1f4bc1b457abf9da9a71d73991b6d06a8dd88f111
```

**(3) The vault refuses an app that is not an account's name: BUILT** (100d39160a). Read first, as the hosts'
text asked: the browser vault DID refuse `psibase/coordinator` (its first check is a pattern with no `/`), but a
string such as `chat-` or `a--b` passed that check and was refused only after the vault had been opened, and a
MISSING app was read as the name `undefined`, which is an account's name, and answered. Now every operation that
takes an app (`ks/app-pub`, `ks/app-xpub`, `ks/app-decap` of every kind, `ks/app-sign`, `ks/app-public`,
`ks/seal`, `ks/open`) checks, before the vault is opened, that it is a string that is an account's name (tested
with the label and twelve other non-names). The terminal's vault process is handed a NUMBER and not a name: it
now refuses a number that is not the number of the name it reads as, and 0, before the module sees it (tested).
A label has no number, so no number can ask for it.

**(2) One operation set, the label inside.** In both ways the vault gains ONE set, `coord/*`, and in none of
them is there an app, a label, a path, a context or a digest among the arguments:

| operation | takes | answers |
|---|---|---|
| `coord/keys` | the account | its three public keys (anybody can compute them; a convenience) |
| `coord/top-open` | 1 to 256 one-time keys of top blocks | a secret each, as `app_decap` does |
| `coord/session` | the host's account and key as read from the chain, the host's nonce, an expiry | the proof for that session |
| `coord/offer` | the packed `Offer`, the receiver's `Account` row as read from the chain | the proof that travels with it |
| `coord/offer-check` | the packed `Offer`, its proof, the sender's `Account` row | yes or no |
| `coord/clear`, `coord/inbox-rule`, `coord/permit` | the packed record, the host's account and key | the proof for that host |

- THE VAULT BUILDS THE FRAME: the type is the operation's, not an argument; the record is a type the vault knows,
  unpacked and packed again by it (a record with bytes after it, or of another type, is refused); `from`
  (`offer`, `permit`) or `to` (`clear`, `inbox-rule`) must be the vault's own account. What is proved is always
  "this account's coordinator says <record of type T>".
- WHO REACHES IT, in the browser: Supervisor's frame, for a message on A CHANNEL IT MADE AS THE DOCK'S OWN (the
  origin that posted is the dock's, the session's app and the channel's app are the dock's, no shell, not the
  terminal page: the gate `intro-ticket.ts` and `seal.ts` have today). NEVER THE BROKER: `psibase_broker` gets no
  method that leads to `coord/*`, with a test that every kind of call (plugin, view, the terminal's) is refused
  one. THE LIMIT, said plainly: the vault's frame cannot itself tell the dock's channel from any other request of
  Supervisor's frame. It answers `coord/*` to Supervisor's `host` as it answers `ks/*`, and it is Supervisor's
  frame that holds the gate, as it holds the stamp of every app today.
- In the terminal: the same set in psicl's vault process, asked by psicl itself and by no app run in it (the
  process's `app_*` operations are what a run app's calls reach; `coord_*` are not among what the terminal's
  broker forwards; tested the same way).

**(4) What the terminal is handed.** The seal key (and in way (a) the pair and host keys) are children of the
first-contact key, which comes from M. So A TERMINAL THAT IS HANDED M CAN OPEN TOP BLOCKS, and in way (a) can
act as the coordinator in full, WITH NOTHING ELSE HANDED. The hosts' text asked that the label's keys be "a
third, named item ... not something the decryption master quietly gives". For the seal key that cannot be had
together with "nothing new is published": a key anybody derives from the row is a key M's holder derives. What
is offered instead: the hand-off NAMES it (`coordinator: true` beside M, which the vault's `cli-login` writes
only for a terminal the person signs in as their coordinator, and without which psicl's vault process refuses
every `coord_*`). That is a switch in the process, not a wall: M in a process's memory is the label's keys in
that memory. In way (b) the signing half IS a third item with a wall (the statement key, from P, which M does
not give).

### (a) Authenticate by key agreement (no signature anywhere; nothing new published)

The owner's suggestion for the ask ("use the encryption key published on the account ... to authenticate"),
applied to the coordinator's orders. A record is PROVED BY A BOX ONLY TWO PARTIES CAN MAKE.

```
context(type, record) = "psibase/coordinator/v1" || u8(len(type)) || type || SHA-256(record)
proof(A -> B, type, record) =
    box_seal( KEM secret of ( A's private key d_A  with  B's public key Q_B ),  context,  record )
        scope = (chain, account = B, app = key-roots);  the KEM's "one-time key" is A's PUBLIC key d_A*G
```

- STATIC-STATIC, NO ONE-TIME KEY. Both keys are long-lived children; the sender's public key takes the place the
  one-time key has in the KEM, so it is in the secret, and it DOES NOT TRAVEL: the verifier computes it from the
  sender's row. An added one-time key would give nothing here: what is proved is who made the record, not that
  it stays secret later, and nothing in an offer is secret from the two.
- ONE SECRET A RECORD. The box's nonce comes from its secret (one box a secret), so the record's own hash is in
  the KEM's context: two different records never share a secret, and the same record gives the same box. It is a
  MAC in the form the library already has, with no new primitive.
- For AN OFFER (and the ack inside it): A = the sender's `pair` key, B = the receiver's `pair` key. THE RECEIVER'S
  COORDINATOR checks it (`coord/offer-check`) and need not believe its host.
- For what an account says TO A HOST (the session; `clear` and `inbox-rule` to its own inbox host; the outbox
  `permit` to its own host; THE POST of an offer at the receiver's host): A = the account's `host` key, B = THE
  HOST'S PUBLISHED KEY. The host checks it with its own private key and so knows WHO posted, to count its caps a
  sender. These need no third verifier.
- A POSTED OFFER therefore carries TWO proofs: one under (sender, host), which the host checks and may drop; one
  under (sender, receiver), which the host CANNOT check and keeps beside the offer for the receiver. The offer's
  fields stay in the clear for the host's own bounds (`from`, `to`, `sequence`, `bytes`, the times).
- Vector: `an_offer_between_two_coordinators` (alice to bob, the record and both vaults' halves; the proof is
  `6353affc…818b61`; another record, type, sender, receiver or use of key does not open).

WHAT IT ASKS OF OTHERS: of a host, AN AGREEMENT OPERATION in the node's vault beside its five (`agree(label,
their key, scope, context) -> secret`, or better `check(label, their key, record, proof) -> bool`), and a
published key of the host's that is FOR AGREEMENT. Today the host's one key SIGNS (challenge answers, root acks,
statements); agreeing with the same key would be, for the host, the mixing refused above for accounts. So: a
second key in the `hosts` row, or a public child of an extended one. The hosts' work's to design.

WHAT STILL HOLDS UNDER (a) (the review's facts, 2026-12-13):
- THE RECEIVER'S HOST STILL KNOWS WHO POSTED: by a session bound to ITS OWN key (the account's `host` key with
  the host's), which nobody else can open for that account at that host. Its caps a sender hold.
- THE HOST CANNOT FORGE AN OFFER (its proof is under the two accounts' keys).
- THE RECEIVER'S OWN CHECK COVERS REPLAY: the offer's `sequence` and times are inside what is proved, and the
  receiver's coordinator takes only a greater sequence from a sender, whatever its host hands it.
- ON THE CHAIN nothing of this is needed in either way: an action's SENDER is the proof there (the transaction
  is signed by the account's key), so what a chain service must know of an order it learns from an action the
  account sends, not from a proof it checks.

WHAT IS LOST AGAINST SIGNATURES, plainly:

1. NO THIRD PARTY CAN VERIFY ANYTHING. A proof convinces exactly the one it was made for, and that one could
   have made it itself (tested: bob makes alice's proof byte for byte). So: the receiver cannot show anybody an
   offer was the sender's; a host cannot show anybody an account ordered a clear, a rule or a permit; AND THE
   CHAIN CANNOT CHECK ANY OF THEM AS PROOFS. The hosts' text says the offer's signature is verified by "the
   host, the receiver's coordinator and the chain's service each": under (a) THE HOST VERIFIES ONLY WHO POSTED,
   the receiver verifies the offer, and a chain service checks no proof; what it needs it has from the sender
   of an action (above), which is so in either way.
2. THIS IS ALSO WHAT IS GAINED: deniability, which the owner asked for in the ask. Nothing an account's
   coordinator ever sent proves to an outsider that it sent it.
3. WHAT A HOST COULD FORGE, since it can make every proof that only it checks: a session of any account AT
   ITSELF; a `clear`, an `inbox-rule`, a `permit` AT ITSELF. What it gains by that: nothing it cannot already do
   by misbehaving (drop or withhold an entry, refuse a sender, hand an account's SEALED outbox blocks to whom it
   likes: it has the bytes). What is lost is EVIDENCE, both ways: an account cannot show that it never ordered
   what the host did, and a host cannot show that it was ordered. Where money follows an order (a permit that
   makes the pinner pay for a guest's fetch) a host could claim a permit that was never given, and its word is
   then all there is. The month's statement is the host's own signed word in either way; under (b) the orders
   behind it could be shown, under (a) they cannot.
   SPELLED OUT: THE HOST CAN FORGE A `clear` AND AN `inbox-rule` (and a `permit`). And two proofs are lost with
   signatures: THE REPLY PROOF (a receiver's ack, or anything a host or a receiver hands back, shows nothing to
   anybody but the one it was made for), and THE PERMIT AS PROOF OF CONSENT (a host that let a guest fetch, and
   charged for it, has nothing to show that the account allowed it).
4. WHAT A HOST CANNOT FORGE: AN OFFER. Its proof is under (sender, receiver), and the host has neither private
   half. A host can still withhold an offer or hand back an older one it was told to replace, as the hosts' text
   already says, and the same end-to-end ack catches it. And a sender can post an offer whose (sender, receiver)
   proof is bad: the host cannot tell, stores it, and counts it against that sender; the receiver drops it.
5. WHOEVER HAS ONE SIDE'S PRIVATE KEY CAN POSE AS ANYBODY TO THAT SIDE (not to others): a leaked `pair` private
   key of bob lets its holder make "offers from alice" that bob's coordinator accepts. With signatures a leak of
   bob's key forges only bob's word. Here the leak is of a child of the first-contact root, which is then gone
   whole in any case.
6. THE ENCRYPTION ROOT NOW SAYS WHO SOMEBODY IS. It still signs nothing, and it is the owner's own suggestion;
   but M's holder (a terminal) can then act as the coordinator at every host, and not only read.
7. A changed `Account` row (removed and published again from another passkey) changes all three keys: proofs
   kept under the old ones no longer check. An offer that waits is posted again by its sender; a host's kept
   `inbox-rule` is sent again by the account's coordinator when it opens (the hosts' text already has both
   repairs for a host that lost its store).

### (b) The statement key signs them (section 9A; awaits the owner's word)

The coordinator's orders are TYPED STATEMENTS under the account's ONE statement key, which comes from P and not
from M, and is published in the `Account` row.

- WHAT IT NEEDS OF THE ROW IS BUILT (section 9A): the `Account` row's optional last member `statement`, and
  the one rule that fills it where it is empty (`publishStatement`; `InitKeys`' trailing member at creation). It
  went in with the service's first version, so that rows made before the owner answers can still gain a
  statement key. Nothing makes one yet.
- THE FRAME has an app's NUMBER in it and the label has none. So a statement of the coordinator's has a domain
  of its own, `psibase/coordinator-statement/v1 || chain || account || u8(len(type)) || type || u32le(len) ||
  body`, with no app field: it differs from every app's statement at the ninth byte, and no `app_state`
  call can produce it. The vault's `coord/*` set is the only signer of that domain.
- A host, the receiver's coordinator AND A CHAIN SERVICE each verify, from the row alone. A host cannot forge an
  order; an order can be shown to a third party; nothing is deniable.
- THE SEAL of the top block is still the `seal` child above (decryption); `pair` and `host` are not used.
- The terminal is handed the statement key as its third, named item (9A), and M's holder alone cannot give an
  order.
- A leak of the statement key forges the account's statements in every app AND its coordinator's orders. (A
  second key from P for the coordinator alone would separate them, at the cost of a second member in the row.)

### Side by side

| | (a) key agreement | (b) statement key |
|---|---|---|
| Published, new | nothing | `statement` in the `Account` row (the member and its fill-once rule are built; nothing fills it yet) |
| Root that authenticates | the encryption root (agrees; never signs) | P's statement key; the encryption root only opens |
| A host verifies an offer | no: only who posted it | yes |
| The receiver verifies an offer | yes | yes |
| A chain service verifies an order | NO | yes |
| A host can forge orders to itself | yes (no gain but the lost evidence) | no |
| Deniable | yes | no |
| Asked of the hosts' work | an agreement key and operation at each host | nothing new (a verifier of one more domain) |
| Terminal with M alone | is the coordinator | opens top blocks; orders need the statement key |
| Depends on | nothing unanswered | the owner's word on the statement key |

The review's lean (2026-12-13, after reading this): (b) FOR EVERYTHING A HOST CHECKS. An order is an account
instructing a provider about data and about who pays; under (a) the host can forge each one, neither side
keeps evidence, and every host needs a new vault operation and a second key. The seal child stays for content,
and nothing from the encryption root signs. THE CHOICE IS THE OWNER'S, with the statement-key question.

## 7. Two passkeys on one account

Worse than under the roots, and said so. Then, one row an account was made by one passkey. Now the first-contact
key is made by whichever passkey first signed in, and EACH APP'S row by whichever passkey first opened that app,
and publication never writes over a row. A phone's passkey opens Chat, a laptop's opens Mail: each device reads one
app, and only one of them reads first-contact mail. Each device says `other-passkey` for the apps (and the first
contact) that are the other's. The cure is the bridge the Vault's README already names (the first passkey's secret
given to the second when it is added); whether it must come before this ships is **WAITS** (9).

## 8. What is kept, renamed, added, removed (against claude/land)

KEPT as it is: `ckd_pub`, `ckd_priv`, `Xpub`/`Xprv`, the 64-bit path, both "no key" cases; `encapsulate`,
`decapsulate`, `box_seal`, `box_open`, `seal_to`, `split_sealed`; `signed_digest`, `sign_for`, `verify_for`; the
broker's stamping and bounds; Supervisor `host/app-keys.ts` and the worker-to-frame door; the vault's `answer.ts`
rule; the service's skeleton and its query gate; the publication machinery; the hand-off's sealing; the terminal's
in-memory-only holder; the failure kinds; KeyNotes; `bip32.json`; the "WHAT IT COSTS" test (now also of the
first-contact key).

RE-PURPOSED: the `enc` root's construction -> the first-contact key (from M, kind 14); `app_public(root, app)` ->
`child_public(xpub, selector)`.

ADDED: M, the extension, plain and labelled extended keys; `Account`, `AppKey`, `publishAccount`, `publishAppKey`, `removeAppKey`, `initAccount`; the pinned publication suffix;
`app_pub`, `app_xpub`, the `key` of `app_decap`; the label bound.

TO BE REMOVED, in two separate last steps: (i) the `enc` root and the per-app encryption key as its public child,
once KeyNotes is on the new keys; (ii) the `sig` root and whatever signing is ruled out, after the ruling. Until
then both stand beside the new keys INSIDE THIS BRANCH ONLY. No compatibility path is to reach head.

## 9. SIGNING: the options as they were laid out; what is CHOSEN is section 9A

What `app_sign` is today: ECDSA under the account's per-app child of the `sig` root, over
`SHA-256("psibase/vault/app-sign/v1" || chainId || account || app || u16le(len) || context || digest)`. The vault
builds that WRAPPER; the app is the broker's stamp. EVERY CALLER PASSES A CONTEXT LABEL AND A 32-BYTE DIGEST THE
PLUGIN COMPUTED: the vault never sees what is stated. So "built by the signer" is true of the wrapper only.

### Every caller (branch tips: chat c0b84b68ec, chat-rooms a454981741, mail 7531e77245, hosts 77e14f407c)

Plumbing on claude/land (not callers of their own): `rust/psibase_client_plugin/src/host.rs:306, 396`;
`rust/psibase_broker/src/broker.rs:2037-2068`; `packages/user/Supervisor/ui/src/host/host.ts:941-946`,
`host/app-keys.ts`; `packages/user/Vault/ui/src/keystore.ts` (`ks/app-sign`), `session.ts` (`appSign`);
`rust/psicl/src/appkeys.rs`, `vaultd.rs:243`; `rust/psibase_vault/src/roots.rs:130`.

| # | Branch, file:line | What is signed today (context; digest of) | Who verifies, with what key | THE TYPED STATEMENT the vault would build |
|---|---|---|---|---|
| | land `KeyNotes/plugin-core/src/lib.rs:253` | a text (`SIGNED`; SHA-256 of it) | the same plugin's `verify` (`:257`): the signer's child of its `sig` root | `text { sha256 }`. A demonstration |
| | chat `Chat/client-plugin/src/keyring.rs:84` | THE ONE DOOR of Chat (`sign_all`); its nine callers: | | |
| C1 | chat `engine.rs:1967` (chat-rooms: `engine.rs:1855`, one at a time) | every MESSAGE sent: the sealed envelope, `sig` zeroed (`chat/…/mail`; `psibase chat/2/sealed`) | each recipient's plugin, before its vault is asked to open (`core/src/keys.rs:142`), under the key PINNED from `key-roots.rootsOf` (`engine.rs:294`) | `envelope { kind: mail, sha256(packed envelope) }`. The envelope is ciphertext and slots: a digest is all the vault can state of it |
| C2 | chat `engine.rs:2534` | receipts, a batch a call: sealed envelopes | the same | `envelope { kind: mail, sha256 }` |
| C3 | chat `engine.rs:1754` | a group operation `{group, seq, prev, at_ms, what}` (`psibase chat/2/op`) | every member's plugin, pinned key | `group-op { group, seq, prev, at_ms, sha256(what) }` |
| C4 | chat `engine.rs:2004` | a knock, in the clear `{from, from_version, to, at_ms, nonce}` | the knocked account's plugin: the signer's key at the version named, from the chain (`engine.rs:2022, 2045`) | `knock { to, at_ms, nonce }` (from is the vault's account) |
| C5 | chat `engine.rs:2057` | a welcome `{from, from_version, to, nonce, at_ms}` | the knocker's plugin (`engine.rs:2068`) | `welcome { to, nonce, at_ms }` |
| C6 | chat `calls.rs:272` | each call signal (offer, answer, candidates…): a sealed envelope | the peer's plugin, pinned key | `envelope { kind: call-…, sha256 }` |
| C7 | chat `direct.rs:326` | a direct channel's introduction: a sealed envelope | the peer's plugin | `envelope { kind: intro, sha256 }` |
| C8 | chat `direct.rs:769` | a hello `{account, version, device, nonce, fp_local, fp_remote}` (binds both DTLS fingerprints) | the peer's plugin | `hello { device, nonce, fp_local, fp_remote }` |
| C9 | chat `direct.rs:835` | a proof: both hellos | the peer's plugin | `proof { sha256(my hello), sha256(their hello) }` |
| | chat `core/src/clear.rs:117-133` | a room line: made and verified in core; signed on chat-rooms through the same door | | `room-line { room, id, at_ms, sha256(text), reply_to }` |
| | mail `Mail/client-plugin/src/keys.rs:110` | THE ONE DOOR of Mail; its four callers: | the recipient's plugin (`keys.rs:54-56`), the signer's child from the directory | |
| M1 | mail `engine.rs:581` | every mail, batched (`CONTEXT_MAIL`; header hash and sealed body) | | `mail { sha256(sealed mail) }` |
| M2 | mail `direct.rs:270` | an introduction (sealed) | | `intro { sha256 }` |
| M3 | mail `direct.rs:549` | a hello `{account, version, device, nonce, fp_local, fp_remote}` | | `hello { device, nonce, fp_local, fp_remote }` |
| M4 | mail `direct.rs:604` | a proof `{my nonce, my device, their nonce, their device}` | | `proof { … the four }` |
| X1 | hosts `XFiles/client/src/lib.rs:196` | a SESSION `{host, domain, account, app, expires_ms, host_nonce}` (`x-files.Session.v1`) | THE NODE: `XFiles/service/src/lib.rs:952` -> `wire/src/lib.rs:1114`. Its key: `app_sig_key` (`service/src/lib.rs:521-531`) reads `key-roots`' row STRAIGHT FROM CHAIN STATE and derives the child for the session's app | `session { host, domain, expires_ms, host_nonce }`: the one a person's eyes could be wanted for (a credential a node accepts) |
| X2 | hosts `XFiles/client/src/lib.rs:250` | a ROOT UPDATE `{account, app, host, domain, root, sequence, bytes, files, time_ms, previous}` (`x-files.Root.v1`) | the node (`service/src/lib.rs:1554` -> `wire:1145`) and the account's own devices reading it back (`wire:1175`) | `root { host, domain, root, sequence, bytes, files, time_ms, previous }` |
| | hosts `XFiles/client/src/lib.rs:372-374` (`sign_order`, from `:403`, `:420`): COMMITTED | a permit order `{…, time_ms, permit{cids, read, readers}}` and a drop `{…, sequence, cids, time_ms}` (`x-files.Permit.v1`, `x-files.Drop.v1`) | the node (`service/src/lib.rs:1191` -> `wire:742`) | `permit { host, domain, time_ms, sha256(cids), read, readers }`; `drop { host, domain, sequence, sha256(cids), time_ms }` |

In every typed statement the account and the app are the vault's and the broker's, never a field the plugin
sends. No service on any chain verifies one of these in a transaction: every verifier is a client plugin or the
node-local x-files.

### The options

**(a) No per-app signing key.** The vault signs with ONE key of the account.
- (a1) the account's ACTIVE key. Nothing to publish; a verifier reads auth-sig. But one key then signs transactions
  and statements; it changes for reasons of control ("sign out other devices"), after which x-files' stored roots
  and every pinned Chat key stop verifying; and auth-sig keeps no history.
- (a2) a STATEMENT KEY of its own, FROM P BESIDE THE MASTER, NOT UNDER IT:
  `statement = scalar( K(P, 15, u32le(statementSeq), u8(counter)) )`. The master stays for decryption only; the
  statement key can be replaced alone (its own sequence) without touching one encryption key; a terminal is handed
  it as a third, named item or not at all. `Account` would hold `statement` and `statement_seq`;
  `setStatement(expectVersion, key)` changes it alone; an `AccountHistory` keeps replaced statement keys (a stored
  x-files root signed under an old one must still verify): the one history with a reader.

**(b) A per-app signing key**: a plain key under the app's extension (label `sig`), its row beside `enc`.

| | (a2) | (b) |
|---|---|---|
| Chat, Mail | the pinned `sign` key is the account's statement key (one an account, any app) | the pinned `sign` key is the signer's `(account, app, plain, "sig")` row; the app publishes two keys |
| x-files | `app_sig_key` reads `Account.statement` from chain state; works for an app's first session with no app row | reads the `AppKey` row: THE ROW MUST BE ON CHAIN BEFORE THE APP'S FIRST SESSION |
| a leak costs | forged statements as the person in every app (messages, x-files sessions and roots on any host). No decryption, no transaction: the key is in no auth-sig row | that app's statements only |
| the wall between apps | THE `app` FIELD OF THE STATEMENT ALONE. A verifier MUST rebuild the statement with the app it acts for (`verify_for` takes the scope; x-files verifies with `session.app`) | the key, and the field |

TYPED OR OPAQUE under (a2). Today every caller sends a digest. With one account key, the stronger form is that the
vault builds the statement from fields (the last column above), so that what is signed for app X cannot be bytes X
chose to look like another kind of statement. For sealed envelopes (C1, C2, C6, C7, M1, M2) the typed statement is
a kind and a digest of ciphertext, which is what is signed today; for the rest it is a handful of fixed fields.
Whether to build the typed forms at once or keep `(context, digest)` under the new key is part of question 2.

**Message rate.** Chat signs every message, and already makes a vault round trip for each (one `app_sign`,
batched where there are several). No timing of it is recorded in the tree, and none was taken for this note.
Under every option the round trip stays (a private key does not leave the vault). If a measurement shows it is
too slow, the cure is a third form, not proposed: the vault signs once a short-lived key the plugin holds.

**Recommendation (the authors', the reviewer's and the coordinator's): (a2), from P with its own sequence.** His
words make the per-app key "for decryption only"; (b) contradicts them and makes x-files wait a block before an
app's first session; (a1) puts a second kind of signature under the transaction key and breaks every pin and
stored root when the person signs out other devices. (a2) costs no more than today (the `sig` root already signs
for every app from one secret) and less: no public derivation, so no "one child plus the row gives all".
**WAITS** (2, 6).

## 9A. CHOSEN BY THE COORDINATOR, CHANGEABLE (2026-12-13)

Under the owner's instruction "don't ask me every detail unless getting it wrong is hard to fix", the coordinator
chose the held items. None of this is the owner's own word; each can be changed.

- SIGNING: option (a2). ONE STATEMENT KEY AN ACCOUNT, from P with its own sequence, NOT from M (the master stays
  for decryption only). Published in the `Account` row. The vault signs TYPED STATEMENTS with the app's name
  inside. The per-app `sig` root, `app_sign` and `Roots` / `History` / `set` go LAST, in their own step.
- `app_secret`: STAYS. 32 bytes from the app's extension for a `context` of 1 to 256 bytes, the output of a KDF
  with a domain of its own (no key of the curve; nothing of the app's keys can be had from it).
- GENERATION: raised when the account's key is changed. NOT BUILT: constant 0, no field anywhere, no storage for
  older masters.
- THE TERMINAL holds, in its vault process's memory only: M, the active key it is already handed, and THE
  STATEMENT KEY as a third, named item. That is LESS THAN HOME: no wallet seeds and no settings keys.
- Rows are removable (section 6). A second passkey and a passkey change are NOT IN THIS CHANGE (the export-format
  note covers them: the blob holds the old vault secret; a second passkey is given the first's master).

### The statement key

```
statement = scalar( K(P, 15, u32le(sequence), u8(counter)) )        S = statement*G, 33 bytes
```

`K` is section 2's (the chain's id and the account are in it). `sequence` is 0. Nothing replaces the key yet, so
no row holds a sequence and there is no history; when a replace action is built it adds them.

WHERE IT IS PUBLISHED: the `Account` row's last member, `statement: Option<Vec<u8>>`, 33 bytes, a point.
**THE MEMBER AND ITS ONE RULE ARE BUILT, FROM THE SERVICE'S FIRST VERSION; NOTHING MAKES OR USES A STATEMENT KEY**
(no derivation in any vault, no signing, no verifier). They are there so that what lands does not decide the
owner's question for him: a create-only row without the member could never have gained it.
- At creation it is the trailing optional member of `InitKeys` (`initAccount`): none, or a key that is checked.
- For a row that exists: `publishStatement(statement)`, sent by the account. It FILLS THE MEMBER WHERE IT IS
  EMPTY and changes nothing else of the row; where the row has a statement key (this one or another) nothing is
  done and the action succeeds, as `publishAccount` does (it may one day ride a person's transaction); NOTHING
  EVER REPLACES ONE. No row: refused. It has no account among its arguments: the sender's row and no other's.
  This is the one write to an `Account` row that is there.
- A row and a record WITHOUT a statement key are packed byte for byte as before the member existed, and what
  was packed then reads as "none" (pinned). The query `account` answers `statement` (hex, or no text).
- `removeAccount` REPLACES NO STATEMENT KEY (the review, S3): what the removed row held is kept in a row of its
  own (`Removed`, never erased) and is the statement key of the row the account publishes next. Why this and
  not "a removed account's key cannot be filled anew": "never replaced" is then true with no exception, also
  against whoever holds the account's signing key; and replacing a statement key is to be an action of its
  own, with a sequence and a history (above), not a side effect of removing a first-contact key. What it costs:
  a statement key filled from a wrong passkey stays until that action exists. Nothing fills one today.
- The same row is why `initAccount` is refused for an account that removed its row: it is not a new account.
  WHAT `initAccount` STILL CANNOT TELL: an account made before this service that never published from a new
  one. Its caller must check that the account is created in the same transaction, before anything calls it.
Tests (`an_account_fills_its_rows_empty_statement_key_once_and_it_is_never_replaced`, and the pins in
`the_init_keys_record_is_these_bytes...`): filled when empty; a second fill with the same key or another changes
nothing; another account's send is its own row's; auth-sig cannot touch a row that is there; what is not a point
is refused; a row without one reads in the table and in the query; at creation with one, without one, with a
bad one.

WHAT A LEAK COSTS: forged statements as the person in every app. No decryption, no transaction: the key is in no
auth-sig row and nothing is derived from it.

### What is signed: a typed statement

```
digest = SHA-256( "psibase/statement/v1" || chainId[32] || account u64le || app u64le
                  || u8(len(type)) || type || u32le(len(body)) || body )
signature = ECDSA(statement, digest)       r || s, 64 bytes, low S, RFC 6979 (as `sign_for` today)
```

- `account`: the vault's. `app`: THE BROKER'S STAMP. Neither is an argument. With one key for every app, THE APP
  IN THE STATEMENT IS THE ONLY WALL BETWEEN APPS: a verifier rebuilds the digest with the app IT acts for and the
  type IT expects, and takes neither from the message.
- `type`: 1 to 32 bytes, a label's alphabet (`group-op`, `session`). It names a record of the app's.
- `body`: THE STATEMENT ITSELF, the packed (pssz) record of that type, at most 1024 bytes. NOT A DIGEST THE PLUGIN
  CHOSE: what the vault signs is what is stated. Where the thing stated is large or is ciphertext, the record
  holds its SHA-256 as a named field.
- WHAT THE VAULT KNOWS AND DOES NOT. It builds the frame (the domain, the network, the account, the app, the
  type, the lengths) and signs the body it was given. It does NOT know each app's records and checks nothing
  inside a body. "Typed" means: an app cannot have signed, under one type, bytes that verify as another type or
  as another app's, and what was signed can be read back as a record. Nobody is asked; nothing is shown.

THE FRAME IS UNAMBIGUOUS: the domain is a fixed 20 bytes, `chainId` 32, `account` 8, `app` 8, every one of
fixed width; `type` and `body` each have their length before them. No two different (chain, account, app, type,
body) give the same bytes. A VECTOR (the shared vectors' first case: chain `08..08`, `alice`
= 351191174077921280, app `chat` = 413636567734563840; type `text`; body the 32 bytes
`c0ce0ba4e8456fec0153da21753ef5fca2d9be90309cef74fe145085d37663b3`):

```
frame (109)  707369626173652f73746174656d656e742f7631  0808…08 (32)  00b82a1b83aedf04  0034ee4d4488bd05
             04 74657874  20000000  c0ce0ba4e8456fec0153da21753ef5fca2d9be90309cef74fe145085d37663b3
digest       db98b2fb129e936e71a3b6039b188abfb2090a1eb01712825d44067b8a013b22
```

THE STATEMENT KEY SIGNS THIS FRAME AND NOTHING ELSE. The vault has NO operation that signs 32 bytes of the
caller's choosing with it: `app_state` takes a type and a body and builds the digest itself. So a signature
under it is always of a frame that begins `psibase/statement/v1`. It cannot be taken for:
- a TRANSACTION's signature: that is under the account's active key, a different key, which is in auth-sig; the
  statement key is in no auth-sig row. And a packed transaction cannot begin with those 20 bytes (its first four
  are a small length, not `psib`).
- a SIGN-IN: the same (a transaction, the active key).
- anything the PASSKEY signs: another key, on another curve (P-256), over WebAuthn's own data.
- today's `app_sign` form: its domain is `psibase/vault/app-sign/v1`, which differs at the ninth byte, under
  another key; and it is removed.

THE RULE FOR EVERY VERIFIER. An app's plugin has statements signed under its own name with no question to the
person: that is the design. So A STATEMENT IS NEVER THE PERSON'S CONSENT TO ANYTHING OUTSIDE THAT APP. A verifier:
1. rebuilds the frame with THE APP IT EXPECTS, the type it expects, and the signer it expects; it does not read
   any of the three from the message and then check "a valid signature";
2. acts only within that app.
x-files, spelled out: a `session` is accepted for app X only if the frame verifies with `app` = X's account (the
Files app's account for a session of Files, `chat` for Chat's). A valid `session` signed under Chat's name opens
nothing of Files': the node's check is `verify_statement(key, chain, account, app = the app the session is for,
"session", body)`, and the session it grants is for that app's files alone. The same for `root`, `permit`, `drop`.

REPLAY IS EACH RECORD'S OWN DUTY (the frame has no nonce and no time). Per type:

| type | authorises something? | what in the body stops a replay, which the verifier must check |
|---|---|---|
| `session` (x-files) | YES: a session at a node | `host_nonce` (the node's own, once) and `expires_ms`; `host`, `domain` |
| `root` (x-files) | YES: replaces the stored root | `sequence` (must be the next) and `previous` |
| `drop` (x-files) | YES: removes files | `sequence` |
| `permit` (x-files) | YES: grants readers | `time_ms` ONLY. **FLAGGED**: a time is not a nonce. Granting the same again changes nothing, but a replayed OLD permit after a later one would restore old readers unless the node keeps the last `time_ms` an account an app and takes only a greater one. It should carry `sequence` as `drop` does |
| `group-op` (Chat) | YES: changes a group | `seq` and `prev` (a chain: each names the one before) |
| `knock` (Chat) | asks to be let in | `nonce`, `at_ms`, `to` |
| `welcome` (Chat) | YES: accepts a contact | the knock's `nonce`, `to` |
| `hello` (Chat, Mail) | binds a direct channel | `nonce` and both fingerprints of THIS connection |
| `proof` (Chat, Mail) | completes it | both hellos (their nonces) |
| `envelope`, `mail`, `intro`, `room-line`, `text` | NO: attribution of a message | the message's own id inside what is hashed; a replay is the same message again and the app keeps it once |

THE CALLS (plugin runtime; the app is the broker's stamp):

```
app_state(expected, items[{ type, body }]) -> [signature]      1 to 256 items; expected: empty, or 33 bytes
```

`expected` is the account's statement key as the caller read it from the directory; another is `other-passkey`
and nothing is signed. `psibase_app_keys::statement_digest(chain, account, app, type, body)`, `sign_statement`,
`verify_statement(key, chain, account, app, type, body, signature)` are the one implementation, shared with the
vault's TypeScript by vectors. `app_sign(expected, items[{digest, context}])` is REMOVED with the `sig` root, in
the last step; nothing is signed both ways.

### Every caller, moved (the same table as section 9, as what it becomes)

`from` and the app are never fields: they are the frame's. A field named `sha256(...)` is 32 bytes. Every verifier
reads the signer's statement key from `key-roots` (`account(...)`, or `keysOf`), pins it as it pins today's key,
and calls `verify_statement` with its own app.

| # | Where (branch tips of section 9) | type | body (pssz record) | Verifier |
|---|---|---|---|---|
| K | land `KeyNotes/plugin-core/src/lib.rs:253` | `text` | `{ sha256(text) }` | the same plugin (`:257`) |
| C1 | chat `engine.rs:1967` (chat-rooms `:1855`) | `envelope` | `{ kind: "mail", sha256(packed envelope, sig zeroed) }` | each recipient's plugin (`core/src/keys.rs:142`) |
| C2 | chat `engine.rs:2534` | `envelope` | `{ kind: "receipt", sha256 }`, one item a receipt in one call | the same |
| C3 | chat `engine.rs:1754` | `group-op` | `{ group, seq, prev, at_ms, sha256(what) }` | every member's plugin |
| C4 | chat `engine.rs:2004` | `knock` | `{ to, at_ms, nonce }` | the knocked account's plugin (`engine.rs:2022, 2045`) |
| C5 | chat `engine.rs:2057` | `welcome` | `{ to, nonce, at_ms }` | the knocker's plugin (`engine.rs:2068`) |
| C6 | chat `calls.rs:272` | `envelope` | `{ kind: "call", sha256 }` | the peer's plugin |
| C7 | chat `direct.rs:326` | `envelope` | `{ kind: "intro", sha256 }` | the peer's plugin |
| C8 | chat `direct.rs:769` | `hello` | `{ device, nonce, fp_local, fp_remote }` | the peer's plugin |
| C9 | chat `direct.rs:835` | `proof` | `{ sha256(my hello body), sha256(their hello body) }` | the peer's plugin |
| C10 | chat `core/src/clear.rs:117-133` (signed on chat-rooms) | `room-line` | `{ room, id, at_ms, sha256(text), reply_to }` | every reader's plugin |
| M1 | mail `engine.rs:581` | `mail` | `{ sha256(header), sha256(sealed body) }`, batched | the recipient's plugin (`keys.rs:54-56`) |
| M2 | mail `direct.rs:270` | `intro` | `{ sha256(sealed introduction) }` | the peer's plugin |
| M3 | mail `direct.rs:549` | `hello` | `{ device, nonce, fp_local, fp_remote }` | the peer's plugin |
| M4 | mail `direct.rs:604` | `proof` | `{ my_nonce, my_device, their_nonce, their_device }` | the peer's plugin |
| X1 | hosts `XFiles/client/src/lib.rs:196` | `session` | `{ host, domain, expires_ms, host_nonce }` | THE NODE (`XFiles/service/src/lib.rs:952`, `wire/src/lib.rs:1114`) |
| X2 | hosts `XFiles/client/src/lib.rs:250` | `root` | `{ host, domain, root, sequence, bytes, files, time_ms, previous }` | the node (`service/src/lib.rs:1554`, `wire:1145`) and the account's devices (`wire:1175`) |
| X3 | hosts `XFiles/client/src/lib.rs:372-374` (from `:403`) | `permit` | `{ host, domain, time_ms, sha256(packed cids), read, readers }` | the node (`service/src/lib.rs:1191`, `wire:742`) |
| X4 | hosts `XFiles/client/src/lib.rs:372-374` (from `:420`) | `drop` | `{ host, domain, sequence, sha256(packed cids), time_ms }` | the node (the same) |

WHAT CHANGES AT EACH, beyond the call:

- The fields `from`, `account`, `app`, `from_version`, `version` leave the signed records (C4, C5, C8, M3, X1, X2:
  they are in the frame, or were a root's version, which is gone). They may stay in the MESSAGE for routing; a
  verifier does not take the signer or the app from them without checking them against who it expects.
- Chat's and Mail's one door each (`keyring.rs:84` `sign_all`; `keys.rs:110`) take `(type, body)` in place of
  `(context, digest)`; their callers build the record instead of hashing it. The batches stay one vault call.
- x-files: `app_sig_key` (`service/src/lib.rs:521-531`) reads `Account.statement` from chain state in place of the
  `sig` root's child. It WORKS FOR AN APP'S FIRST SESSION with no app row, and for an account whose row was
  written at its creation. The node's four verifiers rebuild the frame with the session's app.
- THE PIN: Chat pins one key a contact and uses it in every app (C1 to C10); a pin made under the `sig` root's
  child is made again from the directory at the first statement under the new key (the old key verifies nothing
  new: nothing is signed both ways).
- A statement of over 1024 bytes does not exist in the table: every large thing is in as its digest.

NOT TOUCHED FROM THIS BRANCH: Chat, Mail and x-files are on other branches; this table is what their builders
move to. Built here: the library, the vault's operation, the runtime call, the broker, the hosts, the terminal,
the `Account` row's member, Key notes.

## 10. What changes for each consumer

- **Vault** (`ui/src`): `app-keys.ts`; `session.ts` (`withMaster`, `withExtension`, `withKey`); `keystore.ts`:
  `ks/account-keys`, `ks/app-pub`, `ks/app-xpub`, `ks/app-decap` with a `key`, `ks/child-public`. The grant is
  untouched.
- **Broker / plugin runtime**: `app_pub`, `app_xpub`, the `key` of `app_decap`; the label bound.
- **Supervisor**: `host/app-keys.ts` (the new calls); publication of the account row; the app row WAITS (1).
- **psicl / psibase_vault**: M in the terminal vault's memory beside the roots; the hand-off's one payload.
- **KeyRoots**: section 6; `client-plugin/api`: an entry answers the app's key OR the first-contact child, saying
  which.
- **KeyNotes**: opens both kinds; the first-contact walk.
- **Chat, Mail, Files / x-files** (other branches; not touched from here): a pinned key from `keysOf`; the `key`
  argument; where the app row comes from WAITS (1); their store keys WAIT (4); signing WAITS (2).
- **STAYS**: the items and the answer of `app_decap`, the box, the KEM; who names the app; "nobody is asked" for
  an operation; the terminal's memory-only rule; the failure kinds; `app_sign` and the `sig` root until ruled.

## 11. Order of commits (each verified, each builds)

1. This note. 2. `rust/psibase_app_keys` and the vault's `app-keys.ts`, one file of vectors. 3. The vault's
operations. 4. The plugin runtime, the broker, the terminal's vault. 5. `key-roots`: rows, the create-only
actions, `initAccount`, `removeAppKey`, queries. 5a. Home's account panel: the row an app, Remove. 5b. consent.ts: the suffix, and its tests. 5c. The host appends (only now).
6. Supervisor's `app_publish` and the rest. 7. KeyNotes and the walks. 8. The `enc` root removed. 9. LAST AND APART: signing as ruled, and the
`sig` root removed. Whatever WAITS is built after its answer, in its own commit.

## 12. Tests, the write-up, and the owner's questions

- Unit, both languages on one file: every line of section 2; two accounts on one P differ; two apps differ; two
  labels and the two kinds differ; WHAT IT COSTS: a first-contact child plus the published key gives the
  first-contact key AND NOTHING of an app's own key or M.
- Vault operations: another app's stamp opens nothing; first-contact child of X does not open Y's box; `expected`
  for each kind of key; another passkey; locked; not the host; never a private key in an answer; the partitioned
  frame.
- Chain (psitest): only the account writes either row; a publish over the same row, over another key and
  over the other kind does nothing and does not abort; an app has one row whatever is sent; bad points abort;
  remove, then publish again; the queries refuse a request with no session, another host, `X-Psibase-Via`.
- Broker/runtime: only a plugin; the label's form; the 33rd label; items and contexts.
- consent.ts: the suffix with every branch (own, standing, joined, app folder, evidence); refused:
  alone, with `confirm`, from the terminal page, another app's row, a key under another label, a key that is not the
  vault's answer, one byte of the action changed, a second row, the wrong order, an action of `key-roots` anywhere
  else, and `joined` NAMING `key-roots` (it stays refused with the suffix set aside); a suffix and a race with
  another device still succeeds. host.ts: nothing appended on the terminal channel, with `confirm`, on
  `key-roots`' own page, at `MAX_ACTIONS`, with an older service, when the row is there, when the
  read fails, after a failed transaction; pending after a failure; no second send.
- Walks (headless Chromium, scratch chain; when a build is given): the Key notes walk; FIRST CONTACT: A writes to B
  who never opened `notes-x`, B opens it and reads; the terminal walk.

The write-up for the owner must say: BEFORE: two published roots, any account's key in any app computable by
anybody, one leaked app key plus the root = every app. AFTER: a hashed key an app; one first-contact key an
account; signing as ruled. WHAT AN OBSERVER LEARNS: any signed-in account, for any (account, app) it names,
whether that account has a key there; node operators read all rows. WHAT A LEAKED KEY COSTS: an app's key, that
key; a first-contact child, all first-contact data of the account and nothing else; M (a terminal's memory, the
vault), every app's sealed data, and no signature. What it does not give: forward secrecy; two passkeys (section
7); an account that never signed in cannot be written to.

THE OWNER'S QUESTIONS (the review's nine, being put to him by the coordinator):

1. RULED 2026-12-13: bundled with what the person is already doing; alone only when pre-approved (section 6A).
2. What signs statements: (a1), (a2), (b); and typed or opaque.
3. A passkey change: what goes in the blob the person keeps (the old M, or the old P).
4. May a plugin be handed a lasting secret of its own app (`app_secret`)? Or does the vault seal and open the
   app's store.
5. The terminal: is "the encryption root" M (less than Home), or P (the same as Home)? BUILT AS M by the
   coordinator's decision (section 3); P is his to choose instead, and is a change of the one payload.
5a. NEW: how is a terminal's reading taken back (a new passkey, a generation)? Not designed (section 3).
6. Is the master for decryption only (the statement key from P beside it)?
7. Generation: raised when, and then everything of section 2's "not specified".
8. May a person remove an app's published key?
9. Two passkeys on one account: accept for now, or bridge first?
10. RULED 2026-12-13: yes, and invite acceptance too (section 6B).
11. OPEN (the review, 2026-12-13): THE TERMINAL'S SIGNING KEY AT REST. A terminal keeps the account's active
    key in a file under a passphrase (`rust/psicl/src/signin.rs`, the vault's key files), and where there is no
    keychain the passphrase psicl made is kept beside it. That is a key guarded by a password, against the rule
    that keys derive from the passkey and none sits under a per-device secret. The alternatives: the signing key
    in the vault process's memory only, as the roots are (then every restart of that process is a sign-in
    through the browser); or the terminal's own key approved by the browser, once accounts hold several keys.
    Not built either way; his to rule.
12. RULED 2026-12-13 (the decap oracle: any same-user program reaching `vault.sock` could have every app's
    boxes opened silently): "socket gate locked except for the login handoff used for importing keys to the
    vault". Section 3A.

Also for his eyes, outside this change: a terminal keeps the account's ACTIVE key in a file under a passphrase,
as on head. After this change it is the only thing of the account on a terminal's disk, and it is a key at rest
guarded by a password. And one follow-up this makes possible, not proposed here: in a browser that keeps the
vault's storage apart, an app's grant could carry that one app's extension, ending `vault-apart` for its own keys.

## 13. What is built (kept current)

- dd42c50688: the derivation, both languages, `app-keys.json`. (`Extension::secret` / `appSecret` is in the
  library, reached by nothing: question 4.)
- The vault's operations: `ks/account-keys`, `ks/app-pub`, `ks/app-xpub`, `ks/app-decap` with a `key`,
  `ks/child-public` (`Vault/ui/src/session.ts`, `keystore.ts`, `app-keys-ops.test.ts`).
- The plugin runtime and the hosts: `host::app_pub`, `app_xpub`, `app_decap(key, ...)` with `AppKey`
  (`rust/psibase_client_plugin/src/host.rs`); the broker's stamp, the kinds, the label's form and the 32 labels an
  app a session (`rust/psibase_broker/src/broker.rs`); Supervisor's host (`host/app-keys.ts`). THE TERMINAL
  answers the root's key only and refuses the rest in words until it is handed the master
  (`rust/psicl/src/appkeys.rs`). Key notes still uses the root's key (`AppKey::root()`).
- `key-roots`: the `Account` row's optional last member `statement` and `publishStatement` (fills it once where
  it is empty; never replaces), `InitKeys`' trailing optional member: THE LAYOUT AND THE RULE ONLY, so that the
  statement-key question stays open (9A, 6D). Nothing makes, publishes or uses a statement key.
- `key-roots`: the rows `Account` and `AppKey`, `publishAccount`, `publishAppKey`, `removeAppKey`, `initAccount`
  (auth-sig alone, no row), the queries `account` and `keysOf` (`service/src/lib.rs`, `query-service/src/lib.rs`,
  `service/src/app_key_tests.rs`). The chain tests RUN AND PASS (17: the 8 of the roots and
  9 new, since then 19) on a copy of the switched head's Rust tester (`cargo psibase test`, build of ed046fc82a).
- HOME'S ACCOUNT PANEL: "Published keys", an app a row, and Remove on the person's own press
  (`Home/ui/src/main.ts`, `carry.ts`); the dock's `key-rows` request, taken on the dock's own channel only
  (`Supervisor/ui/src/host/frame.ts`, `publish-roots.ts` `keyRowsAsked`); the query `myAppKeys` (the asking
  account's own rows). Unit and chain tests pass; NOT SEEN IN A BROWSER yet (no walk has been run).
- THE CHECK OF A PUBLICATION (6A, the receiving side; nothing appends one yet): `host/consent.ts`
  `publicationSuffix` and `publicationShape`, in all three places that check (`host.ts` `stores(channel)`, through
  the frame that has the page; `frame.ts` `stores`; `supervisor.ts` `ownKeysOfSubmit`, once before the rounds).
  The two actions are packed in `host/transaction.ts` and their bytes are pinned in both languages
  (`consent.test.ts`, `service/src/app_key_tests.rs` `the_publish_actions_arguments_are_these_bytes`).
- `app_publish(kind)`: the runtime's call and `published` answers (`rust/psibase_client_plugin/src/host.rs`), the
  broker's rule (a plugin, signed in, one of the two kinds, a chain of calls that is the app's own:
  `rust/psibase_broker/src/broker.rs` `app_publish_call`), the terminal's answer `no-vault`.
- THE HOST APPENDS (6A): `host/publications.ts` (the pending list, the device's marks in the host's own table
  `published` under `(host)`, the read before each append) and its two places in `host/host.ts` (`submit`,
  `app_publish`). Home's Remove writes the hold (`publish-roots.ts` `keyRowsAsked`). Tests: `publications.test.ts`
  (through the real check), `host-submit.test.ts` (the supervisor's side with a suffix, signed and refused).
  NOT BUILT of 6A: the dock's notice and Home's panel sentence for a row that holds ANOTHER passkey's key (the
  host marks it, logs it once, and answers the plugin `other-passkey`; no page shows it yet); the appended
  action is not yet counted by an app's fuel budget (the peer's).

- THE ASK'S HOST PART (6C part 7; after the landing commit): the three host calls of the directory's plugin
  alone (`host.rs`, the broker's `key_ask_call`, Supervisor's `host/key-ask.ts`), `key_of`'s third branch and
  `key_reply` (`KeyRoots/client-plugin`, `tests/ask.rs`), KeyNotes carrying the two values, and the walk
  `app-keys-ask.mjs`.

- THE TERMINAL'S SIGN-IN BOUND TO THE TERMINAL (section 3; d0a2276bd1) and THE TERMINAL'S VAULT LOCKED
  (section 3A): `rust/psicl/src/lock.rs`, `vaultd.rs` (`OPS`, `WHILE_LOCKED`, `take_in`, `Status`), `signin.rs`
  (the vault's password before the link; a locked take-in changes nothing of who the terminal acts as),
  `main.rs` (`psicl vault unlock | lock | status | password | idle | reset`). `hold_roots` and
  `$CLPSI_VAULT_IDLE` are gone.

- THE TWO OLDER KEY ROOTS RIDE A TRANSACTION (section 6A): `Supervisor/ui/src/host/publications.ts` (`set` first
  in the suffix; `rootsQuery`, `rootsRowOf`, the mark `ROOTS_MARK_KEY`), `consent.ts` (`SUFFIX_ORDER`,
  `publicationShape`), `transaction.ts` (`packSetRoots`), `app-keys.ts` (`OwnKeys.roots`, `ks/roots` beside the
  three keys). REMOVED: Home's "Publish my older key roots" and the dock's `key-roots` request, end to end.
  It goes away whole when `x-files` reads the statement key (9A).

## 14. Landing note: publication with what the person is doing (2026-12-13)

**What lands.** The account's key and each app's key are published by actions appended to a transaction the
person is already making (6A); rows are create-only and removable by the account; Home's panel lists them, with
Remove, "Publish again", a row for a key that is not this device's, and the keys that changed; `key_of` in
key-roots' client plugin (row first, else the first-contact child); both vaults refuse an app that is not an
account's name; the `Account` row's optional `statement` member and its fill-once rule (layout and rule only);
the ask's library and vault operations (6C part 7; no plugin can reach them until the host's part is built).
KeyNotes is moved to it as the walk's app.

**What `key_of` does, exactly** (corrected after the landing review):
- A CHANGED KEY GIVES NO KEY. Where the chain's key for an account differs from the one this device remembers,
  the app is answered `changed` and NOTHING IS SEALED, to the old key or the new, until the person adopts the new
  one in Home's panel ("Keys that changed", "Use the new key"). It does not go on sealing to the old key.
- A FIRST APP ROW AFTER FIRST CONTACT IS ADOPTED UNSHOWN. Where this device remembers only an account's
  first-contact key and the account then publishes its row for the app, that row's key is taken and remembered
  without a question: the first-contact child and the app's row are two keys by design, and nothing on the device
  can tell the true first row from another's. Whoever holds that account's signing key at that moment can so
  set the key its correspondents seal to, with no `changed` shown. Inherent in first use.
- THE FINGERPRINTS in the panel are 64 bits (four groups of four hex digits of the key's hash): enough to notice
  a change by accident; short against a thief of an account who searches for a look-alike. FOR THE OWNER.
- THE CHANGED KEYS ARE A TABLE OF THEIR OWN (`ChangedKey`, written when `key_of` sees a change, erased on
  adoption or when the chain's key is again the remembered one). The panel's list is read from it, paged whole,
  each entry checked against the chain again. Where it cannot be read the panel says "Could not read whether
  anybody's key has changed."
- ONE APP CAN MAKE THE DEVICE REMEMBER 1024 KEYS (`MAX_REMEMBERED_BY_APP`, counted by the app that asked; a new
  contact costs up to two, the account's key and the app's, and the count never goes down). Past it, `key_of`
  still answers from the chain for that app and remembers nothing new, SO A LATER CHANGE OF THOSE ACCOUNTS' KEYS
  IS USED UNSHOWN: the one place a differing key is taken without the person. IT IS SAID, twice (the second
  review's S5): the answer carries `unremembered` (the app can show it), and Home's panel says of each such app
  "<app> has more contacts than this device remembers keys for; a changed key among them would not be shown."
  Not eviction: forgetting the oldest would drop the watch on a key the person relies on, in silence. Accounts
  already remembered are checked as before. The count is read and then written, so two asks at once can count
  one too few (soft). The number, and what an app does with the flag, are the owner's. The sentence is tested
  in units and NOT WALKED (it needs 1024 keys remembered).
- THE LIST OF CHANGED KEYS SHOWS 128 AND SAYS WHEN THERE ARE MORE ("And more: the rest are listed once some of
  these are settled."; the second review's S4). STILL SO: a changed key OF THE CHAIN'S leaves the list only by being adopted
  or by the chain holding the remembered key again; there is no "forget this key" press for it (an account's
  own differing ANSWER can be dismissed: 6C part 7), and nothing bounds how
  many changed rows one app's asks can cause. An account that republishes many app rows can fill the list.

**The account's row and `removeAccount`** (corrected after the landing review). An account that removes its row
leaves a tombstone (`Removed`, table 4, never erased) that keeps the row's `statement`. So (1) `initAccount`
(auth-sig's, at creation) is refused with `HAD_KEYS` for an account that ever had a row: a removed account is not
a new one; (2) `publishAccount` after a remove carries the tombstone's statement into the new row, so remove,
publish, fill does not replace a statement key. The tombstone keeps it, rather than a removed account being
barred from a statement for ever, because Remove is the ordinary cure for a row with a wrong first-contact key
and must not cost the account its statement key or the right to have one. THE LAYOUT OF `Account` AND `InitKeys`
DID NOT MOVE (pins unchanged); only the table is new. STILL OPEN: `initAccount` checks its sender and "no row,
no tombstone", not that the account was created in the same transaction; whatever calls it must hold to that.
**The terminal.** AT THE LANDING COMMIT AND IN BATCH A a terminal can no longer read a note sealed in the
browser until M is handed to it; signing in the terminal and sealing FROM the terminal still work. (The
terminal's vault refused the app's own keys in words, and its view of `notes-x` wrongly said "Your account has
published no key roots yet".) THE NEXT PIECE HANDS M OVER (section 3, "M handed to the terminal"): the
terminal reads again, and the sentence is corrected. And `auth-sig` pays for `initAccount` as its sender: on a
chain where `auth-sig` has no fuel the action cannot be sent at all.

`initAccount`'s only wall is sender == auth-sig, so it is exactly as strong as the chain's producer keys; on a
chain booted without a block key anyone can send it. (Read: package accounts are under auth-delegate owned by
`root`, `root` by the producers' strong account, `rust/psibase/src/boot.rs`; the producers' auth counts a
producer with an empty claim as agreeing, `packages/system/Producers/service-rs/src/lib.rs` `checkAuthSys`; the
claim is empty where the chain was booted without `--block-key`. The second walk made its wrong row this way.)

**A NETWORK WITHOUT THE KeyRoots PACKAGE: THE DOCK DOES NOT ASK.** The dock's look at its start (for the notice in
the top bar, four seconds after it settles) says `marked` in its `key-rows` request, and the supervisor's frame
answers it FROM ITS MARKS ALONE (`keyRowsAsked`: no `other` mark and no mark on the older roots: no rows, nothing
asked of the node). The account panel's read is the one it makes on any chain; where the node answers it 404
the frame says `no-directory` (`publish-roots.ts` `NO_DIRECTORY`, `publish-roots-doors.ts` `rows`), and Home
then shows nothing about keys and asks for neither the rows nor the changed keys again while its page lives
(`main.ts` `noDirectory`). Nothing is asked to find out whether the service is there. WALKED on a chain booted
without KeyRoots: `KeyNotes/e2e/no-keyroots.mjs`. Faults planted and caught by it: the start look not said to be
one (the walk sees the two requests to the key-roots host); the frame not saying the 404 as `no-directory` (the
panel shows "Published keys" and "Keys that changed" with their could-not-be-read sentences); Home not
remembering it (the panel, opened again, asks again). By the unit tests (`publish-roots.test.ts`, Home
`carry.test.ts`): a start look that reads the chain though nothing is marked; Home's start look not saying `marked`.
THE HOST'S OWN READ before a transaction (`publications.ts` `rows`, `rootsAbsent`) is made ONCE on such a network:
its 404 is remembered while the host lives (`noDirectory`), and after it nothing is read, no vault is asked and
nothing is added, however long after (unit test "A NETWORK WITH NO KEY DIRECTORY"; fault caught: the host not
remembering it reads again after the minute). Any other refusal is still only left alone for that minute.
The walk was run over https (the chain listens with TLS on loopback and on its own socket only).

**THE BUILD MUST INCLUDE CommonApi.** Home's `key-rows` request is validated by `/common/common-lib.js`, which
the node serves from the CommonApi package. With a CommonApi built before this branch, Supervisor's frame DROPS
THE REQUEST SILENTLY and Home's panel shows, after twenty seconds, "Could not read your published keys." and no
rows (seen exactly so on the scratch chain, with a borrowed platform build; fixed by building common-lib from
this branch). A full build does it; a partial deploy of Home and Supervisor alone does not.

**AND EVERY PLUGIN THAT CALLS `key_of` MUST BE BUILT WITH THE DIRECTORY'S PLUGIN.** `KeyOf` gained a member
(`unremembered`) and `changed_keys` answers a record. A plugin built against the older interface crate fails to
read the answer ("pssz: partial unknown optional slot"; seen on the scratch chain with KeyNotes built before
it, fixed by building it again). A full build does it.

**Walked** (headless Chromium, two new accounts with a virtual passkey each, the scratch chain
`psiappk.localhost:8655`, Rust node, billing on; the scripts are in `forum-build/app-keys/notes/e2e/`, outside
the tree). BOTH WALKS WERE RUN AGAIN AFTER THE FIRST REVIEW'S FIXES (2229cab114 installed) AND AGAIN AFTER THE SECOND'S
(the `unremembered` flag, the list's "and more"; Home, KeyRoots and KeyNotes built again): 18 of 18 and 13 of 13.
`app-keys.mjs`:
1. a new account has no published key: sealing to it answers "has published no key" and seals nothing;
2. the app says its key "goes with the next note you send"; the FIRST ordinary transaction carries the account's
   key and the app's key; afterwards the app says "published" and Home lists the row;
3. the SECOND transaction changes nothing;
4. FIRST CONTACT: another account seals to her in an app where she has no row and never transacted; her vault
   opens it for that app, and another app's plugin does not;
5. after the other account's first transaction, a note to it is sealed to its published key, and it reads it;
6. Remove in Home's panel: one transaction, the row is gone and held; the app is told "removed" and its next
   transaction carries no row; the other account then reaches her under first contact and she reads everything
   sealed before; "Publish again" sends nothing, and her next transaction there may then carry the row (in
   this walk the app asks again, and it does).

`app-keys-other.mjs`. The wrong row is made by a direct action (auth-sig's `initAccount`, which a development
chain's package accounts take unsigned) that gives a new account an `Account` row with a key its passkey does
not make:
7. another account seals to her under that key (first contact) and she CANNOT open it;
8. her first transaction applies and publishes her app key; Home lists her ACCOUNT'S row as "not this device's
   key" with its sentence, and the account button has the dot and says so;
9. she presses Remove: one transaction, the row is gone and NOT held, the dot goes; her next transaction
   publishes her own account key;
10. the other account seals to her again and is told HER KEY CHANGED, and nothing is sealed; his Home panel
    lists it under "Keys that changed"; he presses it, it is adopted, the next seal is to her true key, and she
    opens it. (So the plugin's own-view check, `key-roots/view`, holds in the browser, and the changed-key
    table is read there.)
No page error on either device in either walk. Every transaction of both walks passed the fuel rule below on a
chain that bills, so the host's two reads of the resource service work in the browser.

**Not walked; tested in units only.**
- An APP's row that holds another passkey's key, with its dot and Remove (the ACCOUNT's row is walked, above).
- A refused publication (skip one transaction; two in a row, a day).
- `key-roots` itself among the apps refused, and its own page.
- The panel's two "could not read" sentences other than the one seen by accident with the old CommonApi.
- Safari, and any browser that keeps a frame's storage apart.

**Known limits.**
- THE BROWSER HOST DECLINES EVERY `ask`. So `review_key` (the question "use the new key?") is answered "no" in a
  browser without the person seeing it. What the person sees meanwhile: the app says the key changed and seals
  nothing, and the changed key waits in Home's panel under "Keys that changed", where they adopt it.
- NO BALANCE IS READ BEFORE A ROW IS ADDED. Where the chain refuses a transaction that carried a row (its kinds
  `chain` and `out-of-fuel`), the guard of part 5 bounds it (skip one, then a day).
- "THE CHAIN REFUSED" is now said only of what the chain answered (a transaction's error, out of fuel). A node
  that could not be reached, a lost or slow answer, or an HTTP refusal is not counted as a refused publication.
- REMOVE: a wrong-key mark is this device's memory and can be stale, so Remove asks the chain and the vault at
  the press. The account's row is removed only where it is known not to hold this device's key; a stale mark is
  released and nothing removed; where it cannot be told the press says so. An app's own key is HELD BEFORE the
  transaction is sent (released if it is not sent), so that a press that half fails does not leave the app
  publishing again. THE MIRROR GAP (the second review's N13): where the send throws after the transaction was
  pushed and its end is not known, the hold is released and the removal may still land, removed and free to
  come back.
- A row of an APP that another passkey published is known as such only on a device where that app has asked to
  publish (the mark is the device's). The account's own row is checked against the vault directly.
- `flying` (a row that rode a transaction whose end was not seen) is cleared only by "applied" or "failed"; a
  transaction that never settles leaves the row unoffered for the life of the supervisor's worker (until the
  page is loaded again).
- THE ACCOUNT'S ROW RIDES AN APP'S OWN UNASKED TRANSACTION too (one a plugin sends without the person's press,
  where the app is allowed that): the true key, once. FOR THE OWNER to confirm against "an unprompted signing
  must be pre-approved".
- HOME NAMES `key-roots` in its `asks`: its panel reads and adopts through key-roots' plugin, as the person. A
  platform service like the dock's own, not an app; said because of "no per-app special cases".
- NO PRESS PUBLISHES ANYTHING (since 2026-12-13). The account panel had "Publish my older key roots" for the two
  OLD roots (`Roots`), which signing still reads (KeyNotes' sign and verify, the hosts' `x-files`) until the
  statement key of 9A. Those roots now ride a transaction as the keys do (section 6A, "The two older key roots
  ride too"); the row and its request are removed. `set` goes, with the old roots, when signing moves.
- The dot on the account button is looked for once, four seconds after the account is known; a frame not ready
  then shows none until the panel is opened.
- THE TERMINAL: it is handed the two old roots and no master, and refuses the plain and first-contact kinds. So
  KeyNotes on psicl cannot open notes after this change, until the hand-off carries M (section 3).
- Accounts made at sign-up get NO row at creation on this path (the dev provider's sign-up does not hand
  `InitKeys` over): their rows ride their first transaction, as walked.
- Signing is not built (9, 9A). The old roots (`Roots`, `History`, `set`, `ks/roots`, `ks/app-sign`) stay until
  that is ruled.
- THE ASK (6C): the library and the vault's three operations are built and pinned, with one amendment to the
  design (the kind is in the answer's context: part 7). AT THE LANDING COMMIT the host's calls are not there;
  they are built in the commits after it (part 7, "The host's part, built"). The coordinator's label (6D) is
  design text and vectors only.
