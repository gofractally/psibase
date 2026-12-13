# An account's key in an app, which anybody can derive: findings and design

Status 2026-12-12: DESIGN, NOT BUILT. Only the arithmetic exists, tested and unwired:
`packages/user/Vault/ui/src/app-root.ts` and `app-root.test.ts` (commit 49e517705). Why it was not built is in
"Build gate" at the end. This file is meant to be folded into the package README.

The problem. Chat keeps its own key directory (`chat::setKeys`, `service/src/lib.rs:200`); an account that has
never opened Chat has no row, so `send` aborts with "recipient has no chat key" (`service/src/lib.rs:243`) and the
plugin says "<name> has no chat key yet" (`client-plugin/src/engine.rs:355`). The owner: "accounts have known
encryption public keys per app, so we should be able to derive every account's mail encryption key."

## 0. The owner's ruling (2026-12-12), which sections 2.1 and 2.2 now follow

His words: "should we be using extended public keys with k1 curve to derive app encryption keys, which are
independent of signing keys... the app should publish the root extended pub key for encryption, which should be a
private derivation so their compromise doesn't hurt the root signing keys".

1. NOT the on-chain `active` key as the root.
2. A published ENCRYPTION ROOT that is an extended public key on secp256k1 (public key + chain code); per-app
   public keys by public (non-hardened) child derivation from it, the app's name as the child selector.
3. The root itself comes from the account's master secret by a HARDENED (private) derivation on a path separate
   from every signing key, so losing the encryption root never yields a signing key.
4. A child private key never leaves the vault (2.2). A separate root for message SIGNING, derived the same way.
5. Who publishes ("the app should publish"): read as one root pair per account, published once by the platform;
   being confirmed with the owner; 2.1 says what changes if it is per app.
6. The terminal gets the roots at `cli-login` (2.5), and the same never-a-scalar rule holds there.
7. (BUILT SINCE: sections 4 and 4.1 are what Chat does now.) Not built in the run that wrote this: Chat kept its stand-in (a random seed sealed by the vault, its own key rows)
   until the vault operations exist; no shortcut that hands app code a derived key.

## 1. Findings: what the tree has

### 1.1 What an account publishes

- **Two secp256k1 signing keys, and nothing else.** auth-sig's record is `owner` and `active` (`AuthKey`: verifier,
  key, seq), partner, delays, state (`packages/system/AuthSig/include/services/system/AuthSig.hpp:174-200`).
  Accounts' row is the auth service and sequence numbers (`packages/system/Accounts/include/services/system/Accounts.hpp:29-43`).
  No encryption key, no key per app, nothing from the vault.
- **Sign-up tells the chain exactly those two keys.** The vault's passkey page sends `{ ticket, name, owner, active }`
  to the sign-up service's finalise address (`packages/user/Vault/ui/src/passkey/page.ts:510-511, 591-607`;
  `passkey/signup.ts:98-110`); XSignup builds `auth-sig::newAccount(name, owner, active)` in a transaction the
  SPONSOR signs (`packages/local/XSignup/src/XSignup.cpp:1172-1181, 1207-1237, 1713`). The new account signs
  nothing at birth except its sign-in (`signup.ts:212-232`, claim `verify-k1`).
- **Those keys are hash-derived (hardened in effect).** `owner = scalar(H(3, root, account, ownerSeq))`,
  `active = scalar(H(4, ownerSecret, account, activeSeq))`, root = `H(1, PRF output)`
  (`packages/user/Vault/ui/src/passkey/account-keys.ts:1-12, 67-109`). No public derivation between them.

### 1.2 How per-app keys are made today

- `P = H(8, root, account)` is the vault secret from the passkey, the same on every device
  (`account-keys.ts:118-127`, `derive.ts:164-166`; made while the prompt is up, `passkey/ops.ts:142-150`). A vault
  made since 2026-12-10 has V = P; an older one keeps P beside V, sealed (`session.ts:119-205`, `store.ts:302-310`).
- An app's secret is `V_S = K(V, 4, service)`, an HMAC (`derive.ts:171-177`); its sub-seeds `K(V_S, 2|3, service, name)`
  (`derive.ts:179-190`); its settings key `K(K(P, 4, app), 6, app)` (`derive.ts:192-201`, `session.ts:221-233`).
  Every step is an HMAC under a secret: **hardened**. Nobody outside can go from anything public to an app's key.
- The suites sit BELOW a sub-seed: `bip39-bip32-k1-v1` (`derive.ts:222-236`) and `slip10-p256-v1`
  (`derive.ts:238-290`). SLIP-10 allows non-hardened steps (`derive.ts:275-278`), but the master is the app's
  hardened sub-seed, its chain code is never published, and `extendedPublic` exists for secp256k1 only
  (`core.ts:252-259`). So the non-hardened steps help nobody who does not already hold a key the app published.
- **Conclusion: no per-app public key can be derived by anybody from what is on chain today, by the vault's own
  derivation.** The owner's premise does not hold in the tree as built. (One thing IS on chain that an additive
  tweak could be hung on, the `active` key: section 2.7, alternative A0, and why it is not recommended.)

### 1.3 Who can reach which vault operation

| Caller | What it reaches | Where |
|---|---|---|
| (a) an app's PAGE | `seal` / `unseal` only: bytes in, bytes out, under the app's settings key | common-lib `messaging/client-plugin.ts:133-139, 190-192`; Supervisor `host/seal.ts:42-58` decides the app (the ORIGIN that posted, or the app the dock made the frame for) and the account; `main.ts:136`, `host-entry.ts:80-82` carry it as `ks/seal` / `ks/open` (`Vault/ui/src/keystore.ts:333-334, 416-428`) |
| (b) an app's CLIENT PLUGIN (wasm) | nothing. `rust/psibase_client_plugin/src/host.rs:196-298` has query/read/subscribe/submit/tables/files/outside/present/ask/sleep and no vault call. Confirmed. | (The OLDER component plugins have `host:vault` (`packages/user/Host/plugin/vault/wit/world.wit`: `public-key`, `sign`, `derive-secret`, …, served by `Supervisor/ui/src/supervisor.ts:586-631` and `Vault/ui/src/answer.ts:182-211`), owner = the calling service. Chat's plugin is not one of those.) |
| (c) the DOCK (Home) | as a page: `seal`/`unseal` for app `home`. As the frame-maker: it names the app of each frame it made (`host/seal.ts:47`). It holds no key and has no vault call of its own; `dock.peer` (`Home/ui/src/peer.ts`, DOCK-APPS.md section 12) passes bytes and says "seal the blob yourself". | |
| (d) the TERMINAL | `rust/psibase_vault` is a separate module holding KEY FILES: `seal/open/export/public/unlocked/spki/sign/lock` of an account signing key (`rust/psibase_vault/src/lib.rs:56-79`). It has no P and derives nothing. It gets the account's signing key from `/cli-login.html` (Vault README "Pages"; `rust/clpsi/src/handoff.rs`). The Supervisor refuses the terminal page any sealed data (`host/seal.ts:44`). | |

Only Supervisor's `host` may send `ks/*` to the vault's frame (`answer.ts:94-102`). Under an app's pages in a browser
that partitions storage the frame holds ONE app's grant and refuses another's (`keystore.ts:368-370`; the grant is the
signing key, `V_S`, the settings key: `enter/grant.ts:24, 50-51`, `enter/make-grant.ts:46-73`).

### 1.4 The owner's rules that bind this

(`psibase-keys-derive-from-passkey.md`; Vault README "V comes from the passkey".) Every key derives from the
passkey; no device-random root of anything needed on another device. Each app has its own keys. "All
encryption/decryption occurs in vault and is passed back": an app never receives its keys, the vault picks the key
by the calling app. And: no legacy fallbacks, one convention.

Chat's stand-in breaks the first rule knowingly (a random seed in Files, `DESIGN.md:29-34`, `ui/src/identity.ts`)
and the third (the plugin holds `Identity`: `core/src/keys.rs:41-47`, `client-plugin/src/engine.rs:1389`).

## 2. The design

A general building block, beside the introducer. Nothing in it is Chat's.

### 2.1 The scheme (as ruled by the owner, 2026-12-12; see section 0)

Two ROOTS per account, each an EXTENDED key on secp256k1 (a key and a 32-byte chain code, BIP32's form): one that
things are sealed to (`enc`), one that signs messages (`sig`). No key is used for both ECDH and signatures.

```
THE ROOT (private, in the vault only; a HARDENED derivation on a path of its own, apart from every signing key
of the account):
  I            = HMAC-SHA-512( key = "psibase/key-root/v1", K(P, kind, counter) )      kind 8 = enc root, 9 = sig root
                 K = derive.ts's: HMAC-SHA-256(P, u32le(1) | u8(kind) | chainId[32] | account u64le | counter u8)
  d_root       = I[0..32] as a scalar (counter raised until it is a valid one);  c_root = I[32..64]
  XPUB_root    = ( P_root = d_root*G  (33 bytes compressed),  c_root (32 bytes) )      PUBLISHED ONCE (2.3, 2.6)

AN APP'S KEY (public derivation, BIP32 CKDpub, non-hardened; ANYBODY, from the published root and the app's name):
  the app's account number is 64 bits and a BIP32 child index is 31, so the selector is a PATH OF THREE
  non-hardened steps, the number's bits from the top:   i1 = bits 63..42 (22 bits), i2 = bits 41..21, i3 = bits 20..0
  one step:    I = HMAC-SHA-512( key = c_parent, serP(P_parent) | ser32(i) );  P_child = P_parent + I[0..32]*G;  c_child = I[32..64]
  P_app        = CKDpub(CKDpub(CKDpub(XPUB_root, i1), i2), i3).P
  d_app        = the same three steps on the private side (d_child = d_parent + I[0..32] mod n)     THE VAULT ALONE
```

- **Not the account's on-chain `active` key as the root** (alternative A0 is out): a lost encryption root must
  never yield a signing key, so the roots come from P by a hash step of their own (kinds 8 and 9; the account's
  owner and active keys come from the passkey root by other steps: `passkey/account-keys.ts:67-109`). Nothing can
  be computed from an encryption root, public or private, toward the account's signing keys, or the other way.
- **From P, not V.** P is the secret that is the same on every device with the passkey. Where P is not in the
  vault yet, the operations answer `locked` with `passkey: true`.
- **Which app.** The three path steps are a fixed, stated encoding of the app's account number, so any client
  computes the same key for `(account, app)`; nothing is registered per app.
- **ONE LINE TO CHANGE, awaiting the owner:** "the app should publish the root extended pub key" is read here as
  ONE pair of roots per ACCOUNT, published once by the platform (dock/vault), every app deriving from it. If he
  means each APP publishes a root of its own for the account, then: the root row is keyed `(account, app)`, the
  root is `K(K(P, 4, app), kind, counter)` (under the app's own hardened secret), the three-step path is dropped
  (the row's key IS the app's key), and an account that never opened the app has no key there (the sender's
  message is held, as in section 3). Everything else in this document stands.
- The secp256k1 curve is the vault's `bip39-bip32-k1-v1` suite's (`derive.ts:222-290`, `@scure/bip32`), so the
  derivation code exists in the vault; Chat's suite 1 (P-256 today) becomes secp256k1 when this is built (Rust:
  `k256`, to be checked against the offline registry).
- `Vault/ui/src/app-root.ts` (committed 49e517705) implements the EARLIER additive tweak on P-256. It is not
  wired in; it is replaced by the BIP32 form above when this is built, and its "WHAT IT COSTS" test carries over
  unchanged in meaning (below).

### 2.2 Security argument

**Read with the ruling of section 0:** the text below was written for an additive tweak on P-256. BIP32 public
derivation is the same construction with a keyed hash (the chain code), and the same argument and the same cost
hold: THE EXTENDED PUBLIC KEY PLUS ANY ONE CHILD PRIVATE KEY GIVES THE PARENT PRIVATE KEY, and so every app's key.
Therefore a child private key NEVER leaves the vault: an app gets operations (open this content key; derive this
shared secret through a KDF; sign this digest), never a scalar. This settles former open question 4: NO grant
carries an app's scalars. What follows from that and is still open: in a browser that keeps the vault's storage
apart under each app's pages, the vault's frame there holds no root and cannot do the operation by itself, so the
operation is carried to a place that can (the vault's frame under the dock, which the dock's own grant serves, or
a visit to the vault) - a design point for the build, listed in section 7.

Publishing `P_root` is publishing a public key: recovering `d_root` from it is the discrete logarithm on P-256.
`t` is a hash of public values, so `d_app = d_root + t` is exactly as hard to find as `d_root` (each determines
the other), and `P_app` gives nothing `P_root` did not. Sealing to `P_app` is ECDH with a fresh sender key and a
KDF, which stays secure when the receiver's keys are related by known public offsets as long as the raw shared
point is never given out (the vault returns only a KDF output, 2.4); ECDSA under additively derived keys whose tweak
commits to the public key is the BIP32/Taproot situation and has been analysed (Groth and Shoup, "On the security
of ECDSA with additive key derivation and presignatures", 2022). **The known cost of additive tweaks: `t` is public,
so whoever learns ONE app's private key learns `d_root = d_app - t` and with it the account's key in EVERY app**
(`app-root.test.ts`, "WHAT IT COSTS", demonstrates it). Per-app isolation therefore rests entirely on the owner's
rule that keys never leave the vault: the vault uses `d_app` for the app the supervisor names and wipes it.
Consequences: (i) **no stand-in may hand app code its `d_app`**, not for a day; that would be worse than today's
random seed, which exposes Chat only. Chat keeps its present stand-in until the vault operations exist. (ii) Under
an app's pages in a partitioning browser, the vault's frame can only work from its grant, so the grant must carry
that app's two private scalars: root-equivalent material in the vault's own (non-exportable) storage under every
app the account entered. It is still only the vault's origin that can read it, but "a partition holds one app's
keys" (README, `answer.ts:104-113`) becomes "one app's operations, with root-equivalent keys". Open question 4.

Compared: **hardened derivation** (what the vault does today) isolates apps even if an app key leaks, and cannot
be derived publicly. **Both at once** exists only with other mathematics or by giving up the premise:
(a) identity-based encryption (Boneh-Franklin on BLS12-381: the root is a master public key, the app's name the
identity, the vault extracts a per-app key that reveals nothing of the master). `@noble/curves` already has the
curve, but it is a pairing construction we would assemble ourselves, it covers sealing only, and Rust needs a
pairing crate in Chat's core. (b) Root-signed, hardened per-app keys published lazily: isolates, but an account
that never opened the app has no key, which is the bug being fixed; using it "when present, else the tweak" is a
dual path. For SIGNING alone (b) costs nothing (a signer is present by definition and can attach its certificate),
but it buys isolation only for a key that is never handed out anyway, at 97 bytes a message.
**Recommendation: the additive tweak, with every private operation in the vault, and the row's `suite` byte
reserved so that IBE can become suite 2 if the grant question (ii) is judged unacceptable.**

**Two roots, not one root with two labels.** With one root, an app's sealing and signing keys differ by a public
constant: one scalar family would answer both an ECDH oracle and a signing oracle. No attack is known when the
ECDH output is hashed, but separate secrets make it not a question, let the two be rotated or suspended apart,
and cost 33 bytes on chain. (Tested: a leaked sealing key gives nothing of the signing root.)

### 2.3 Where the roots live on chain

A small new service, **`key-roots`** (Rust, with its pql query service), not a field of an existing one:

```
Roots    { account, version: u32, suite: u8 (1), seal_root: [33], sign_root: [33], set_at }      pk account
History  { account, version, suite, seal_root, sign_root, set_at, replaced_at }                  pk (account, version)
action   set(expectVersion: u32, suite: u8, sealRoot, signRoot)   sender = the account; both must be points of the curve;
         expectVersion = the row's version (0: none); refused if equal to the row; version = expectVersion + 1
queries  roots(account), rootsOf(accounts <= 64), rootAt(account, version)
```

- Why not auth-sig: a system C++ service whose record is "who controls the account"; `newAccount`'s signature is
  used by XSignup, the CLI and tests; and accounts under another auth service need roots too. Why not Accounts:
  the same. Why not Profiles: a profile is what a person says about themselves and another team's package; a key
  that decides who can read your mail should not sit beside a display name. Why not Chat: the block is general.
- **Who may set: the account, in a transaction it signs** (`get_sender()`), nobody else, no sponsor path.
- **Versioning.** `version` rises by one at every change; old rows stay in `History` so a signature made under an
  old root can still be checked (today's known limit, `DESIGN.md:256-257`, goes away).
- **What peers pin: `(account, version, seal_root, sign_root)`**, the ROOTS, once per account for all apps'
  derivations in that app's store. A higher version is taken and the app shows "safety info changed"; a lower one
  is refused (as `engine::place` does today, `DESIGN.md:224-228`).
- Readable by any signed-in account from any app's plugin (a public directory). How a service marks a query so is
  whatever the platform's current rule is (open question 6).

### 2.4 The private operations (the vault; nobody is asked anything)

Three more `ks/` operations, answered to Supervisor's `host` only like `ks/seal` (`answer.ts:94-102`), `app` named
by the caller exactly as for `seal`:

```
ks/roots      { account }                                        -> { seal: hex33, sign: hex33 }          public keys only
ks/app-decap  { account, app, expected?: hex33, items: [{ eph: hex33, context: hex (<= 256 bytes) }] (<= 256) }
                                                                 -> { secrets: [hex32] }
ks/app-sign   { account, app, expected?: hex33, digests: [hex32] (<= 256) }
                                                                 -> { signatures: [hex64] }                ECDSA P-256, RFC 6979, low S
```

- `decap` is a KEM, never a raw ECDH: `secret = HKDF-SHA-256(salt = chainId, ikm = x(d_app * eph), info =
  "psibase/vault/app-kem/v1" | account u64le | app u64le | eph[33] | P_app[33] | context)`. The app unwraps its own
  content key with the secret. A sender computes the same from `P_app` and its ephemeral secret (a pure helper,
  2.6). `eph` must be a valid point other than infinity. The app's name is in the KDF as well as in the key.
- `sign` signs `SHA-256("psibase/vault/app-sign/v1" | chainId | account u64le | app u64le | digest)`, so a
  signature under an app key is never a signature of anything else.
- `expected`: the `P_app` the caller derived from the chain's row. If this device's passkey gives another key
  (a second passkey, 3), the answer is `expected-public-key-mismatch` (the code exists: `core.ts:234-238`).
- Locked vault: `locked`; P not here yet: `locked` with `passkey: true`; partitioned frame with another app's
  grant: `no-key`. As `ks/seal` (`keystore.ts:354-375`). Batches because an inbox page is 50 mails.
- Vault changes: `session.ts` gains `rootsOf` / `appDecap` / `appSign` beside `settingsKeyOf`; `keystore.ts` the
  three cases; `enter/grant.ts` + `make-grant.ts` carry the two root PUBLIC keys and the app's two private scalars
  (grant format version rises; grants are re-made at the next entry).

### 2.5 Who names the app, and how each caller reaches the operations

Unchanged from `seal`: the Supervisor's frame names the app from the origin that posted, or from the frame the dock
made (`Supervisor/ui/src/host/seal.ts:42-58`); a request has no field for an app.

- **A page**: `clientPlugin().appOpen(items, account)` / `.appSign(digests, account)` beside `seal`/`unseal`
  (common-lib `messaging/client-plugin.ts`), through the same `sealWhose` decision (generalised, same tests).
- **A client plugin (wasm): a new host call, not its view.** `host::vault_decap(items) -> Vec<[u8; 32]>` and
  `host::vault_sign(digests) -> Vec<[u8; 64]>` in `rust/psibase_client_plugin/src/host.rs`, served by Supervisor
  `host/host.ts`. The app is the plugin's OWN app as the host loaded it (the rule `vaultCall` already applies:
  the caller is read from what only the Supervisor writes, `supervisor.ts:586-600`); the account is the one the
  host runs as. Reason: mail arrives in the subscription's task with no page at the root (`DESIGN.md:193-198`);
  going through the view would mean a second `sync_wanted`-style pump for every mail, in every view, and a
  terminal view that cannot do it at all. Nothing is signed for the chain and nobody is asked, so the "a page must
  be at the root" rule for transactions does not apply; a per-app rate cap does.
- **The terminal gets the roots (the owner, 2026-12-12: "yes the terminal gets the roots").** At `cli-login` the
  vault's page hands the terminal's vault (`rust/psibase_vault`, a process of its own under clpsi) the account's
  two ROOT private keys with their chain codes (enc, sig), beside the account's signing key it already hands
  over, so sealed apps (Chat, Mail) work in clpsi. IN TRANSIT exactly as the signing key travels today: after the
  passkey was used on `/cli-login.html`, sealed with HPKE to a one-time key the terminal made and put in the
  link it printed (`Vault/ui/src/cli-login/{hpke.ts,cli-login-link.ts,page.ts}`), posted only to
  `http://127.0.0.1:*` (the page's `form-action`), and only after the page read the account's present key from
  the chain. AT REST as the terminal keeps the signing key today: a key file per secret, the secret under
  AES-256-GCM with a key made from the user's passphrase by PBKDF2-HMAC-SHA256, the file's name authenticated
  with it (`rust/psibase_vault/src/lib.rs`, header). THE RULE "A CHILD SCALAR NEVER LEAVES THE VAULT" HOLDS IN THE
  TERMINAL TOO: the roots live in the terminal's vault process and nowhere else; a client plugin or a view under
  clpsi gets the same two operations as in a browser (decap, sign), named by the broker for the calling app,
  never a scalar and never a root. So the two host calls are answered in the terminal as well, and Chat's
  terminal view reads and writes sealed messages: it is not "open Chat in a browser".

### 2.6 Publication: the platform does it, once per account

One function, `ensureRoots(account)`, in the **Supervisor's host frame** (beside `learn`, `host-entry.ts:104-116`),
because that frame is under the dock AND under an app's page at its own address, so there is one path for both:

1. read `key-roots.roots(account)`; ask the vault `ks/roots`;
2. row absent and the vault answered: submit ONE transaction `key-roots::set(0, 1, seal, sign)`, signed with the
   account's key the usual way (`ks/sign`), with NO question, as a pinned shape of the host's own in
   `host/consent.ts` (like the app-folder write, `consent.ts:131-141, 367-378`): exactly one action, that
   service, that method, `expectVersion` 0, the two keys byte for byte what the vault just returned;
3. row present and equal: nothing; remembered per (account, device) so an ordinary load asks nothing;
4. row present and DIFFERENT: nothing is published. The account is on a passkey that is not the one its roots were
   made from (3). Replacing roots is never automatic: it is a button on the vault's own page, after the passkey.

- **At sign-up**: the first page a new account lands on (the `ks/arrived` hand-off) has this frame, so the root is
  on chain seconds after the account exists, paid from the fuel the sponsor gave it. XSignup is not changed: its
  creation transaction is the sponsor's and cannot speak for the account (`XSignup.cpp:1172-1181`), and a
  sponsor-set root would let whoever runs sign-up read the account's mail.
- **Existing accounts**: the first time any device opens the dock (or any app) with the vault unlocked and P in it.
- How it is authenticated: the transaction's sender is the account and it carries the account's signature; the
  service checks nothing else.
- The public half (derive `P_app`, KEM encapsulation, the signature's digest wrapper, verification) is a pure
  library for everybody: `rust/psibase_app_keys` (new crate, no host) and the same in common-lib, both held to
  the vectors of `app-root.test.ts`.

### 2.7 Alternatives not taken

- **A0: tweak the account's `active` key (already on chain; no publication, every auth-sig account addressable at
  once, the terminal already holds it).** Not recommended: with the additive caveat a leaked app key would be the
  account's signing key, not just its mail; the active key changes for reasons of control (`setActive`, recovery,
  a replaced passkey), which would cut mail off each time; it is the key handed to terminals and carried in every
  grant; and one scalar would both sign transactions and answer ECDH. It is the cheapest way to make the owner's
  sentence literally true, so it is open question 1.
- **A1: no per-app key, seal to `P_root` and put the app in the KDF only.** Equivalent isolation under the
  vault-only rule and one multiplication cheaper for senders; but there is then no per-app public key to pin,
  show as a safety number or bind a handshake to. The KDF binds the app anyway (2.4).
- **A2: IBE; A3: certified hardened keys**: 2.2.

## 3. What it does NOT give

- **No forward secrecy.** One long-term key per (account, app); a later compromise of the sealing root opens every
  sealed mail of every app that was kept anywhere (as today for the chat seed, `DESIGN.md:62-65`).
- **The root is everything.** Compromise of `d_root(seal)` reads all apps' mail; of `d_root(sign)` forges in all.
- **An account that has not signed in since this shipped has no row.** PICKED: **the message is held on the
  sender's device and sent when the root appears**, not refused. It is stored in the sender's sealed outbox as
  `waiting` with the note "waiting for <name> to sign in" (the state exists: `DESIGN.md:102-104`,
  `carrier.rs:50`); the plugin asks `rootsOf` for waiting recipients at start, at `sync`, and when the
  conversation is opened; after 30 days it becomes `failed`. Reason: the owner's complaint was that such an
  account cannot be written to at all, and the row appears by itself at that account's next sign-in. Limits said
  in the UI: it is on this device only until sent. A GROUP cannot take a member with no root ("can be added once
  they have signed in"): a group message with a member who cannot read it is not held.
- **Several passkeys.** Two passkeys are two Ps, so two pairs of roots; the chain holds one. In a browser where
  the second was added while the vault was open, P is the first one's and all is well (README "More than one
  passkey"). On a device that only ever saw the second, `ks/app-*` answers `expected-public-key-mismatch`: the app
  says "this device's passkey is not the one your keys were made with" and can neither read nor sign. The cure is
  the README's unbuilt bridge (P of the first passkey wrapped for each later one); this design makes that bridge
  required rather than nice to have.
- **A passkey replaced.** New P, new roots. Publishing them is the explicit press on the vault's page (version
  rises; peers see "safety info changed"). Mail sealed to the old root and not yet read is lost unless the old
  vault is still open somewhere or comes back from its backup file.
- **Accounts with no passkey** (services; accounts made with a key file, `genesis`-style): no P, so no roots,
  ever, under "everything derives from the passkey". The picker says, for an account whose auth service is not
  auth-sig or that is a service: "<name> is not a person's account and cannot be written to" (no hold). An
  auth-sig account with a key file is indistinguishable on chain from one that has not signed in yet, and would
  be held for 30 days: open question 2.
- **Metadata**: the row says the account has signed in since this shipped, and when its roots changed.
- **Not hidden from the vault's origin**: a script running in `vault.<root>` can use every app's key.

## 4. What Chat changes (one way to get a peer's key; no dual path)

Removed: the Keys table, `setKeys`, `has_keys` and both "no chat key" aborts (`service/src/lib.rs:47-62, 171, 200-221,
239-244, 323`); queries `keys` / `keysOf` (`query-service/src/lib.rs:56, 110-158`); `Identity`, `from_seed`, the
`enc`/`sign`/`own` infos (`core/src/keys.rs:18-120`; `own_key` has no caller); `unlock(seed)`, `make_seed_needed`,
`publish_keys`, `settings_read/write`, `mismatch`, `published` (`client-plugin/src/engine.rs:108-124, 1360-1416`,
`lib.rs:291`); `ui/src/identity.ts` and its test (495 lines); the `identity` file in Files.

Changed, core (`chat-core` stays pure: no host, so every private step becomes "give me the digest / take the answer"):
- `keys.rs`: `PinnedKey { account, version, seal_root, sign_root }` + derived `enc`/`sign` via `psibase_app_keys`;
  `verify_digest` verifies the vault's wrapped digest.
- `seal.rs:83-131`: `seal` becomes `seal_unsigned(...) -> (Sealed, digest)` + `attach(sig)`; slots use the KEM of
  2.4 with context `"chat/1/slot" | from | to` (`slot_key`, `seal.rs:51-54`, goes). `open` (`seal.rs:166-179`) takes
  the slot's 32-byte secret instead of an identity.
- `receive.rs:79-88`: two steps. `check(sealed, lookup)` verifies the signature under the pinned root FIRST (public;
  the vault is never asked about mail that is not from who it says) and returns `{ eph, context }`; `finish(secret)`
  opens and applies the conversation rules.
- `hello.rs:50-59, 87-88, 115-123`, `group.rs:289-305`: each maker returns the digest to sign; `attach(sig)`.
- Suite byte of `Sealed` becomes 2 (formats change; chains are re-created).

Changed, plugin: `engine::place` (`engine.rs:582-`) = `check` -> `host::vault_decap` (one call per inbox page) ->
`finish`; `send_body` / `take_work` / `author` (`engine.rs:932-1030, 1139-1166`) = build -> `host::vault_sign` ->
attach; `chain_keys` (`engine.rs:242-246`) reads `key-roots.rootsOf`; `ensure_pins` (`engine.rs:335-355`) returns
"no root" as a state, not an error, and `carrier::route` answers `Wait("waiting for <name> to sign in")`;
`status()` loses `published/mismatch/key_version`, gains `keys: "ready" | "locked" | "other-passkey"`.
THE STORE KEY (rows at rest): see section 4.1, which replaces what this paragraph first proposed (a per-device
random key sealed by the vault) and the fixed-point `decap` it rejected.

Changed, views: `ui/src/app.tsx` boot (no seed, no mismatch screen; "vault locked" and "other passkey" states);
the picker's three sentences (3); `cli-view`: "open Chat in a browser" until open question 3 is answered.

### 4.1 The store key and the own-device key (AS BUILT; FOR SECURITY REVIEW)

Two secrets of the account's own in Chat, neither a key of the curve. Both come from ONE vault operation made for
this purpose, `host::app_secret(expected, context)` (browser: `ks/app-secret`; terminal: `app-secret`; the
construction and its tests are the platform's: `packages/user/Vault/README.md`, "An app's own secret";
`rust/psibase_app_keys::app_secret`):

```
app_secret(context) = HKDF-SHA-256( salt = chain id,
                                    ikm  = d_root[32] || c_root[32]     (the PRIVATE root things are sealed to)
                                    info = "psibase/vault/app-secret/v1" || account u64le || chat u64le
                                           || u16le(len(context)) || context )

STORE KEY      = app_secret("chat/store/1")     as the vault answers it; nothing else derives it
OWN-DEVICE KEY = app_secret("chat/own/1")       defined; NOT ASKED FOR BY ANY CODE TODAY (see below)
```

`expected` = the account's public key in Chat that things are sealed to, as the plugin derived it from the roots
the chain holds: a vault opened with another passkey answers `other-passkey`, not a key that opens nothing.

RULED (owner, 2026-12-12): THE ROOTS' VERSION IS NOT IN THE SECRET, and that is accepted. `app_secret` depends on
the chain, the account, the app, the context and the root private material of the passkey; not on which version
of the roots the chain holds. So the store key is the same before and after the account publishes roots again
from the same passkey (what was written on a device still opens), and it changes only when the root material
itself does (another passkey). Nothing in the store is re-sealed when a roots version changes.

How Chat uses the store key (`client-plugin/src/keyring.rs`, `store.rs`, `core/src/store.rs`): asked ONCE when
Chat is opened (`open`), held in the plugin's memory (`Zeroizing`), and from it per row: the row's key in the
host's table = first 16 bytes of SHA-256("psibase chat/1/rowkey" | store key | table | 0 | the row's own key);
the row's value = AES-256-GCM under HKDF-SHA-256(store key), a random 12-byte nonce, AAD = table | key. When the
vault refuses anything while Chat is open (locked, apart, another passkey) the plugin drops what it held in
memory, the store key with it (`engine::close`), and `status().keys` says which.

Properties, each with its test:
- The same on every device of the passkey, another for another passkey, account or network
  (`core/tests/bounds.rs`: `two_devices_with_one_passkey...`; Vault `key-roots-ops.test.ts`).
- Never what opening a box answers, for any one-time key or context, including a box "to oneself" and a context
  made to imitate the secret's info (`core/tests/bounds.rs`: `the_store_key_and_the_own_key_are_the_vaults_secrets...`;
  `rust/psibase_app_keys/tests/vectors.rs`: `an_apps_own_secret_is_its_alone...`).
- Vectors: `core/tests/bounds.rs` `key_derivation_vectors_are_stable`; `rust/psibase_app_keys/vectors/cross.json`
  (member `app_secret`), made by the TypeScript vault, made again by the Rust, and checked a third time with
  Python's `hmac`/`hashlib` alone.
- A device whose vault is of another passkey does not open Chat and reads none of the rows
  (`client-plugin/tests/private.rs`, `keys.rs`).

WHY NOT a `decap` on a fixed point (what the first build of this section did, and what was replaced): it made
the operation that opens messages also the source of a long-lived key, with the context string the only thing
between the two. A dedicated operation has its own domain and its own key material, so no input to `app_decap`
can ever produce it, and one construction serves every app.

RISKS AND WHAT IT DOES NOT PROTECT (flagged for review):
1. A LONG-LIVED SECRET IS HANDED TO APP CODE. Unlike the account's keys (never out of the vault), the store key
   is in the Chat plugin's memory while Chat is open. Whoever reads that memory can decrypt THIS DEVICE'S Chat
   store (history, pins, drafts) for as long as the account's roots stand. It gives nothing of another app,
   nothing to open a message in transit with, and no ability to sign.
2. EVERY DEVICE HAS THE SAME STORE KEY. A store copied from one device opens with the key from another device of
   the same passkey. This is intended (a second device needs nothing handed over) and it means a device is not
   a separate compartment.
3. ROTATION ONLY WITH THE ROOTS. The key changes exactly when the account's key roots are replaced by another
   passkey's. Chat does NOT re-seal then: a device whose vault is of the new passkey derives another store key
   and finds none of the old rows (it starts empty, as a new device does); a device still on the old passkey is
   told `other-passkey` and opens nothing. Old rows stay on the device as ciphertext nobody is offered a way to
   open. There is no "change the store key" without changing the passkey.
4. NO FORWARD SECRECY AT REST. One key seals every row for the life of the roots.
5. `chat/store/1` IS THE STORE'S VERSION, not the message schema's: a schema bump leaves the store readable. A
   change of how rows are sealed takes `chat/store/2` and a migration that holds both keys at once.
6. THE OWN-DEVICE KEY HAS NO CALLER. The channel between two devices of one account is verified by the account's
   signatures over both DTLS fingerprints (`core/src/hello.rs`), so nothing needs a shared symmetric key today.
   The context is fixed (`chat_core::keys::OWN_CONTEXT`) and tested to differ from the store key; the plugin never
   asks the vault for it. If it gains a use, that use needs its own review (what it authenticates, and that a
   device holding it can then impersonate another device of the account to a third).
7. A PRE-EXISTING RULE WORTH A LOOK: an envelope signed under an OLDER version of its sender's roots is still
   accepted where that version was pinned before the change (`engine.rs`, `Look::pin`: mail in flight when the
   keys changed). After a recovery from a compromised passkey the old key can therefore still speak to peers
   who pinned it. Not changed in this release.

## 5. Build order, with rough sizes (lines changed, tests apart)

| # | What | Where | Size | Tests |
|---|---|---|---|---|
| 1 | Public library: tweak, KEM encap, digest wrapper, verify | `rust/psibase_app_keys` (new); common-lib | 250 + 120 | 250: the TS vectors byte for byte; Rust seals, TS vault opens |
| 2 | Vault: roots, decap, sign; grant fields | `Vault/ui/src/{session,keystore,answer}.ts`, `enter/{grant,make-grant}.ts` | 300 | 350: two devices one passkey; old vault without P; app X cannot use Y's key; not-host refused; partitioned grant; batch limits; `expected` mismatch |
| 3 | Service `key-roots` + queries + package | `packages/user/KeyRoots` (new) | 350 | 400 (psitest): only the account sets; version rules; history; bad points |
| 4 | Supervisor: page calls, plugin host calls, `ensureRoots`, pinned shape | `Supervisor/ui/src/host/{seal,host,consent,frame}.ts`, `host-entry.ts`, `main.ts`; common-lib `client-plugin.ts` | 450 | 500: a page of X asking as Y; the dock's frame label; another account; terminal refused; publication only when absent and only that shape; never over a different row |
| 5 | Plugin host API | `rust/psibase_client_plugin/src/host.rs`; clpsi driver ("not in the terminal") | 120 | 100 (`tests/runtime.rs`) |
| 6 | Chat core two-step | `Chat/core/src/{keys,seal,receive,hello,group,wire}.rs` | 500 | 400 (existing suites rewritten) |
| 7 | Chat service/queries minus keys | `Chat/service`, `query-service` | -150 / +30 | 300 of `service/src/tests.rs` rewritten |
| 8 | Chat plugin | `Chat/client-plugin/src/{engine,lib,carrier,store,answers}.rs`, `api` | 700 | 500: mail to an account with no root waits and goes when the row appears; other-passkey device |
| 9 | Chat views | `Chat/ui`, `cli-view` | -500 / +150 | `app.test.tsx` rewritten |
| 10 | e2e | scratch chain | - | alice writes to bob who never opened Chat; bob opens it and reads; a fresh sign-up has its row before its first page settles; a second device with the same passkey reads the same mail |
| 11 | terminal (ruled 2026-12-12: it gets the roots): roots hand-off, `rust/psibase_vault` decap/sign | `Vault/ui/src/cli-login`, `rust/psibase_vault`, `rust/clpsi` | 400 | 300 |

About 3,400 lines of code and 3,400 of tests without step 11, in five packages (Vault, Supervisor + common-lib,
the plugin runtime, a new service, Chat). 1-5 are the platform and do not touch Chat; 6-10 must land together
(formats change). Step 1's TypeScript half of the arithmetic is done (`app-root.ts`).

**Migration.** Pre-release: chains are re-created, there is no legacy path. On a chain that is kept anyway,
installing step 7 drops the Keys table and every mail in the mailbox sealed under suite 1 is unreadable; the
plugin's device store (sealed under the old seed's store key) is not found and starts empty; the `identity`
file in Files is orphaned (the plugin removes it once with `app_remove`).

## 6. Build gate: why this run designed and did not build

The gate was all-or-nothing: vault derivation + published root + tweak with tests, lazy publication, vault
operations reachable by Chat, Chat switched with tests and e2e green, no dual path. That is steps 1-10: a new
service and package, a new plugin host call in the runtime and the Supervisor, a grant format change in the
Vault, and a rewrite of the signing/opening seam through Chat's core, plugin and UI, while other agents hold
uncommitted edits in `Chat/client-plugin/src/engine.rs`, `Chat/ui/src/app.tsx` and their tests, and other teams
are migrating the Supervisor and the Vault. Not finishable and provable in one run without a half-built middle,
and the half-built middle here is dangerous in a specific way (2.2 (i)). So: the design, and the one piece that
is useful either way and touches nobody's files.

## 7. Open questions for the owner

ANSWERED 2026-12-12: question 3 (the terminal gets the two root private keys at `cli-login`; section 2.5; step 11
of the build order is no longer conditional). ANSWERED 2026-12-12 (section 0): question 1 (new roots, as extended keys on secp256k1; not the active key) and
question 4 (no grant carries scalars). NEW from the ruling: where the private operation runs in a browser that
partitions the vault's storage (2.2); and whether "the app should publish" means per account or per app (2.1).
The remaining questions below stand as written.


1. **A new root, or the `active` key as the root (A0)?** The design says a new root (blast radius, rotation,
   key separation). A0 makes every existing auth-sig account addressable today with no publication.
2. **Accounts with no passkey** (key-file accounts, the dev chain's): never addressable, or may the vault derive
   roots from the account's imported signing key where it holds one (`ks/import`)? That bends "everything derives
   from the passkey" for accounts that have none.
3. **The terminal**: hand the two root private keys to the terminal's vault at `cli-login`, or is Chat (and any
   sealed app) browser-only?
4. **The partitioned grant** carrying an app's two private scalars (root-equivalent, in the vault's own storage
   under each app): acceptable, or is that the reason to go to IBE (suite 2) for sealing?
5. **Held, not refused**, for an account with no root yet; 30 days; groups cannot add such a member. Agreed?
6. **`key-roots` is a public directory** readable by any signed-in account from any app's plugin: which of the
   platform's permission rules makes a query that open?
7. **The second-passkey bridge** becomes required (a device with only the second passkey cannot read sealed mail).
   Build it before this, or ship with the "other passkey" screen?
8. **Trigger**: the Supervisor's host frame under any page (one path, also covers an app opened outside the dock),
   as designed, or strictly the dock only?
9. `derive-secret` (older plugins, `answer.ts:205-208`) hands derived bytes to app code and is flagged in the
   Vault README; it is unrelated to these roots but should not be used as a shortcut to them.
