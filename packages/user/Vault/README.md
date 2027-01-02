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
object-src 'none'`. They differ in two directives only (`site-settings/`),
except the two frames of a sealed run (below the table):

| Page | What it is | `frame-ancestors` | `form-action` |
|---|---|---|---|
| `/` (`index.html`) | The vault's own page: see, lock, back up or restore one account's vault, or open a locked one with its backup file; show or take in a recovery phrase, or destroy keys, when an app asked | `'none'` | `'none'` |
| `/passkey.html` | Where the account's passkey is used (sign-up, log-in, unlock, replacing a key); the visitor is sent here and back | `'none'` | `'none'` |
| `/frame.html` | The frame Supervisor talks to: signatures and the key store, by message; it shows nothing | `<root>` and `*.<root>` | `'none'` |
| `/cli-login.html` | Signs a terminal client in: hands the account's signing key, sealed, to a listener on this computer | `'none'` | `http://127.0.0.1:*` |
| `/grant.html` | On the way into an app, in a browser that keeps the vault's storage apart under each site: names the app and the account and gives the app's pages their keys, sealed to the vault's frame there | `'none'` | `'none'` |
| `/enter.html` | The frame of the node's entering page on an app's host: says whether a key is needed there, and takes the grant; it shows nothing | `*.<root>` | `'none'` |
| `/runner.html` | Where sealed modules run ([Sealed runs](#sealed-runs-data-only-one-module-can-read)): a walled frame inside `/frame.html`; it shows nothing | `<root>` and `*.<root>` | `'none'` |

`/frame.html` also has `frame-src 'self'`, so that it can hold the runner's
frame and nothing else. `/runner.html` has a policy of its own: `default-src
'none'; script-src 'self' 'wasm-unsafe-eval'; worker-src blob:; sandbox
allow-scripts`. It is the one page of the vault that may compile wasm, and
`sandbox` takes the vault's origin from it: it has no storage, no cookie and
no reach into any other page. It has no `connect-src`, so it reaches no host
at all.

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

A grant is dropped, never by age: when the account's **epoch** is not the one
it was made at (signed out of the browser, the vault locked by its holder,
keys destroyed, or the epoch begun anew after its cookie went:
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

## The seed, and the secret key that writes it

Everything of one person on one network comes from 32 bytes, the seed, and a
seed comes from one of three places:

- **A passkey that answers** (PRF): the leading 32 bytes of `H(11, answer)`
  of its one answer of 32 bytes (`passkey/account-keys.ts` `seedOf`; `H` is
  SHA-512 over the suite's number, a purpose's number, the network's id and
  the fields). The network's id is in `H`, so a passkey's seed is of one
  network, and a seed that leaks exposes that network and no other.
- **A secret key typed in a passkey's place** ("Other options",
  `passkey/secret-key.ts`): the key IS the seed. It is typed as the account's
  password, with the account's name as its username, so that a password
  manager fills and saves the pair.
- **A passkey that gives no secret** (no PRF): a seed the vault makes at
  random and shows once as the passkey's password, for a password manager to
  keep (`passkey/fallback.ts`).

A seed is written in one form, the wallet import format (WIF) of a secp256k1
key: the 32 bytes with four check bytes, in base58, 52 characters of which
the first is K or L. The check shows a typo before anything is asked of the
network. Nothing a person types or reads as a key is hex. The codec is
common-lib's (`src/wif.ts`; in the terminal's module, `rust/psibase/src/wif.rs`).
What is read: the 52 characters, and the older form of 51 that starts with
5; what is no character of a key (the spaces and line ends of a paste) is
dropped, and no letter's case is changed. A key written for a test network
is not taken, and the page says so. While the field holds no whole key the screen's button is off and the
reason is beside it. What is written is always the 52 characters. 32 bytes
that are no key number (zero, or not below the group's order) become one by
the rule the signers have, `(bytes mod (n - 1)) + 1` (`asSeed`).

The derivation, the secret keys that are read and the texts that are
refused, each with its reason, are in `vectors/derivation-v3.json`, written
whole by `vectors/make_vectors.py` (Python's standard library and its own
base58 and curve arithmetic; nothing of the page's). The page
(`ui/src/passkey/derivation-v3.test.ts`, `secret-key.test.ts`) and the
terminal's module (`rust/psibase_vault/tests/derivation_v3.rs`) are held to
that one file.

No screen shows a person their secret key today. The root that comes of a
seed, and what comes of the root, are in the next section.

## V comes from the passkey (decided 2026-12-10)

**What the design said, and what replaced it.** gofractally/psibase#2334
(sections 2, 7 and 8, as this code cited them) made the vault secret V at
random the first time an account was unlocked in a browser, kept it there as
one wrapper per passkey (V under a key from that passkey), and meant it to
reach another device as a copy of the wrapper kept by the node ("a new
device goes passkey, root, guest log-in, fetch, unwrap"). The node's copy
was never built, so a vault existed in the browser it was made in and in the
backup files its owner saved, and everything that hung off V (every app's
secret, and the settings key) differed from device to device. The owner
overruled that on 2026-12-10: "the passkey is what is supposed to be
portable across devices, everything must derive from it."

**What is so now.** `P = H(8, root, account)`, its leading 32 bytes
(`passkey/account-keys.ts` `vaultSecretOf`; suite 3, gofractally/psibase#2554:
`H` is SHA-512 with the network's id in it, and the root is the 64 bytes
everything of one person on one network is made of: `H(1, W)`, where W is
`SHA-512("psibase/vault/passkey-secret/v1\n" || seed)` and the seed is 32
bytes, `passkey/account-keys.ts` `rootOfSeed`).
P is made where the wrap key is made, while the passkey's prompt is up, and
wiped with it: there is no prompt more than there was.

- A vault made from now on has **V = P** (the record says `rooted`). Any
  device with the passkey makes the same V, the same app secrets `V_S` and
  the same settings key, with nothing fetched from anywhere. Everything that
  hung off V keeps its derivation from V.
- **A vault from before keeps its V** (made at random; nothing is migrated
  and nothing re-derived: its wallets, sub-seeds and state are exactly as
  they were). The first time its passkey OPENS the vault in that browser
  after the upgrade (a sign-in, or unlocking a locked vault; a passkey use
  that only shows or rotates a key does not open it), P is kept BESIDE V,
  sealed under `K(V, 7)` (`portable` in the record). Until then nothing
  changes at all for it. Walked across the upgrade of the page on a scratch
  chain by `demo/e2e/vault-upgrade-walk.mjs`.
- **The settings key is made from P and from nothing else**
  (`session.ts settingsKeyOf`: `K(K(P, 4, app), 6, app)`, which for a rooted
  vault is the `K(V_S, 6, service)` the derivation always named). In a vault
  from before, whose passkey has not been used here since, there is no
  settings key yet: the frame answers `locked` with `passkey: true`, and a
  grant carries 32 zero bytes for it. Nothing had ever been encrypted under
  the old, per-browser settings key (nothing asked for it), so none is lost.

**Existing vaults: beside, not migrated.** *Migrating* (making V := P in an
old vault) would change every app secret under it: the wallets and sub-seeds
made from the old V would be gone unless each app moved its funds first.
*Beside* costs one more sealed field and a rule (what must be the same on
every device comes from P; what an old vault already made stays on V), and
strands nothing. What it leaves: an old vault's app secrets stay
per-browser, as they were; they travel by the backup file.

**The cases the random V was for.**

- *More than one passkey* (a keychain passkey and a YubiKey). Two passkeys
  have two roots, so two Ps. In a browser where the vault is unlocked, a
  second passkey is given a wrapper of the SAME V (as before), and the P
  that stands is the first one's; so on that browser both passkeys open one
  vault with one settings key. **On a device that never saw the account, the
  second passkey makes another V and another settings key**: the person
  sees the app's defaults there, not their settings, until the two are
  bridged. THE BRIDGE IS NOT BUILT: a wrapper of the first passkey's V under
  each later passkey's wrap key, kept with the account's passkey list (which
  is already found and read from the root: purposes 5 and 6, and the
  largeBlob labels), so that a device with only the second passkey fetches
  one small record and unwraps. Until it is, the vault's own page must say,
  where a second passkey is added, that the second passkey alone opens a
  separate vault on a new device. `store.ts wrapperUnit / takeWrapperUnit /
  nodeCopy` are the hooks; `nodeCopy` still stores nothing.
- *A passkey replaced* (the account recovered with a new one). Where the
  vault is unlocked when the new passkey is first used, V is wrapped for the
  new passkey and P stands: nothing is lost on that browser. An unlocked
  vault takes as the account's only a passkey that makes the signing key
  the chain names for the account, the chain's record read: what a passkey
  says of itself decides nothing there, and where the record cannot be read
  nothing is wrapped. Where the vault is
  locked, the new passkey opens nothing of it and it is left as it is. Its
  backup file opens it in that browser (gofractally/psibase#3461): the
  vault's own page, at "Locked", takes the file and its password ("Open
  with a backup file…"), and the account's passkey at hand is then given a
  wrapper of the same V beside the ones that are there, so P stands and so
  does the vault's own state. The file must be that vault's own: its secret
  opens the check value the record keeps. A vault whose record keeps none
  is not offered the file there (the file restores it in another browser).
  On every OTHER device the new passkey
  makes a new V: app secrets and settings made under the old passkey are
  not reachable there without the bridge above or the backup file. The page
  that replaces a passkey must say so before it is done: "Your apps' keys
  and settings were made from the passkey you are replacing. Unlock your
  vault here first, or save a backup file, or they stay behind."
- *An account that does not exist yet* (the provisional vault of a sign-up):
  V = P of the passkey just made. A sign-up that was given up and started
  again with a new passkey makes the vault again from the new passkey
  (`startAgain`), as before; a vault that is not provisional is never
  replaced.
- *The root is not kept after the prompt*: P is made during the prompt, like
  the wrap key, and what is kept of it is V (the browser's non-exportable
  cache, as before) or the sealed `portable`.

**The backup file and the grant.** Both are unchanged in format. The backup
file is still needed: for what cannot be derived (imported phrases, erasable
sub-seeds: the vault's state, which is per browser), for a vault from before
(its V), and for an account whose passkey is lost. Restoring a backup makes
a vault with the file's V; if that is not P, P is kept beside it at the
passkey's next use, as above. The grant (`enter/grant.ts`) carries the
settings key made from P (or none).

**Alternatives not taken.** (a) The node's copy of the wrapper, as #2334 had
it: one more thing to fetch before a vault can be made, a window in which
two devices each mint a V, and a service to keep it; the owner's rule makes
the first passkey need none of it. (b) The settings key from the root
directly: the root is deliberately not kept after the prompt, and a key per
app under it would be a second tree beside V's. (c) Migrating old vaults:
above.

**Each app has its own keys, as before** (the owner, 2026-12-10: "each app
gets its own encryption keys so secrets from one app don't leak to others").
Re-rooting V changes nothing of this: an app's secret is `K(V, 4, service)`
and everything of the app's comes from it (its sub-seeds; its settings key
from `K(P, 4, service)`), so two apps of one account have unrelated keys
(tested), and no app's key can be made from another's. WHO MAY ASK: the
vault's frame answers its key-store operations to the Supervisor's `host`
only (`answer.ts`); under an app's pages in a browser that keeps storage
apart, the frame holds ONE app's grant and refuses a request that names
another (`keystore.ts`: `grant.app !== request.app`: `no-key`). THE HAND-OFF
TO AN APP'S PAGE IS NOT BUILT (the vault's `ks/seal` and `ks/open` have no
caller in the Supervisor). When it is, the app must be named by the Supervisor from the
ORIGIN of the page that asked, never from anything the page says, and a
request that names another app than its origin must be refused, with a test
of exactly that.

**All encryption and decryption is done in the vault, and the result is
passed back** (the owner, 2026-12-10). An app never receives its settings
key. The frame has two operations (`keystore.ts`, `session.ts sealBytes /
openBytes`): `ks/seal { account, app, name, data }` gives the sealed bytes,
`ks/open { account, app, name, sealed }` gives the bytes back. AES-256-GCM
under the app's settings key (from P), with the network, the account, the
app and the name as additional data: what was sealed for one app, account or
name does not open for another, and what was changed does not open. THE
SEALED BYTES ARE ONE PACKED RECORD (`sealed-data.ts` `VaultEnvelope`, pssz: a
version byte, 1; the nonce, 12 bytes; the ciphertext with its tag), the same
bytes the terminal's vault writes (`rust/psibase_vault/src/sealing.rs`), so a
block sealed by either opens in the other. There is one form and no reader
of another. What is not that record (JSON text with the nonce and the
ciphertext in hex, too) is refused as no sealed data. What is that record and
does not open (it was sealed for another app, account or name, or it was
changed) is refused in other words: not sealed for this app and account, or
changed. At most 256 KiB a call (settings, not files); the name and the size
are held to their rule before the app's key is made, so what is refused for
either has no key made for it. Neither asks the person anything: a
locked vault answers `locked`, and the caller goes on with its device copy
and tries later (common-lib `settings.ts load`). The operation that returned
the key to the host (`ks/settings-key`) is removed. WHO NAMES THE APP: only
Supervisor's `host` may call these (`answer.ts`), and it must name the app
from the origin of the page that asked. THAT CALL IS BUILT (2026-12-11):
a page's `seal` / `unseal` (common-lib `clientPlugin()`), carried by
Supervisor's frame, which decides the app (the origin that posted; in the
dock, the app the dock made the frame for), the account (the one the page's
host runs as; another is refused there) and the size before this frame is
asked (`Supervisor/ui/src/host/seal.ts`, tested there). The vault's own
words for a refusal are not passed on to the page: it is told `locked`,
`refused` or `unavailable`. ONE MORE CALLER of `ks/open`, also Supervisor's
`host`: to answer a page at its own address the account's appearance on a
device where the dock never ran, it opens the dock's settings file as the
dock's data of the signed-in account and hands the page the appearance and
nothing else (`host/user-preferences.ts`).

WHAT INSTALLING THIS PAGE DOES TO A VAULT THAT EXISTS (walked across the
upgrade, `demo/e2e/vault-upgrade-walk.mjs`, on a clone of the live chain's
data and on a gated chain, 2026-12-11): NOTHING, until the passkey next
OPENS that vault in that browser (a sign-in, or unlocking a locked vault);
then ONE sealed field is added beside what was there (`portable`: the
passkey's secret, sealed under the vault's own V). V is not re-derived, no
key is changed or removed, and the record's other bytes are what they were.
UNTIL THEN such a vault is unlocked but has no settings key: `ks/seal` and
`ks/open` answer `locked` with `passkey: true`, nobody is asked anything,
and an app's settings stay on the device (the helper's device copy) and are
written the first time the key is there.

**Where a secret still leaves the vault's own page, as read on 2026-12-10**
(not an audit; each is the existing design and none was changed here):

| What | To where | Stays because |
|---|---|---|
| The grant: the account's signing key, the app's `V_S`, its settings key and its entries of the state (`enter/grant.ts`, `make-grant.ts`) | The vault's OWN frame under an app's pages, in a browser that keeps storage apart; sealed to a one-time key of that frame, kept under a key the browser will not export | It does not leave the vault's origin, only its own page's storage. The settings key in it is used by the frame to seal and open there; under the new rule it could carry less (the frame needs the settings key, and `V_S` only for the app's signing sub-seeds) |
| What a passkey just unlocked, from `/passkey.html` to the frame in Supervisor's sign-in page (`passkey/held.ts`) | The vault's own frame, the same way | The same |
| The account's signing key, sealed, on `/cli-login.html` | A terminal client on this computer | A terminal signs for itself; the person asked for it, after the passkey |
| A recovery phrase shown; the backup file (V under a password) | The person | Theirs to keep; each after the passkey |

Signatures leave, keys do not: `sign`, `ks/sign`. How Supervisor's own
worker signs is a separate design and was not reviewed here.

**Tests.** `src/portable.test.ts` (vectors; two devices and one passkey; an
old vault; two passkeys; a sign-up started again; seal and open: the round
trip, another device, another app, name or account, a changed file, a caller
that is not the host, a locked vault, the limits).

## Key roots: an account's key in every app (ruled 2026-12-12)

**What it is.** An account has two ROOTS, each an extended key on secp256k1
(a key and a 32-byte chain code): one that things are sealed to (`enc`), one
that signs messages (`sig`). Their PUBLIC halves (65 bytes each) are
published once, for the account and not for any app, in the service
`key-roots`. From a public root and an app's account number ANYBODY derives
the account's public key in that app (BIP32 public derivation, the number as
a path of three non-hardened steps): an account can be written to in an app
it has never opened. The vault alone derives the matching private key. The
formulas, the suite (`psibase-k1-hkdf-sha256-aes256gcm-v1`) and its
domain-separation strings are at the top of `ui/src/key-roots.ts`; the same
bytes are made by `rust/psibase_app_keys`; both are held to BIP32's test
vectors and to one file of shared vectors (`rust/psibase_app_keys/vectors/`).

**Where the roots come from.** From P, the vault secret from the passkey, by
a hardened step of their own (`K(P, 8 | 9, counter)` then HMAC-SHA-512 under
`psibase/key-root/v1`): apart from the account's signing keys (which come
from the passkey's root by other steps) and from every app's secret. Nothing
can be computed from a root toward a signing key or the other way. They are
made each time they are needed and stored nowhere. A vault whose V is not P
and whose passkey has not been used here since has no roots yet (`locked`
with `passkey: true`), exactly as it has no settings key.

**THE RULE: A PRIVATE KEY OF A ROOT OR OF AN APP NEVER LEAVES THE VAULT.**
Public derivation has a price: the published root plus ANY ONE app's private
key gives the root's private key, and with it the account's key in every app
(`key-roots.test.ts`, "WHAT IT COSTS", does the subtraction). So an app is
given OPERATIONS, never a key:

**Stated property (deliberate).** An account's key in an app is a
NON-HARDENED child of the published root: three BIP32 steps whose tweaks
are computed from public things alone (the root's public key and chain
code, both in the chain's row, and the app's account number). That is what
lets anybody compute an account's per-app PUBLIC key from the published
root, and it is chosen for that. Its consequence is exact: an app's private
key is the root's private key plus those three public tweaks, so one app's
private key together with the public root IS the root's private key
(subtract the tweaks), and from it the account's key in every app. THIS
HOLDS FOR BOTH ROOTS, each for itself: `enc` and `sig` are derived to an
app by the same path and the same function (`app_path`, `ckd_priv`,
`ckd_pub` in `rust/psibase_app_keys/src/lib.rs`; `appPrivate` in
`ui/src/key-roots.ts`), so a leaked sealing key of one app gives the `enc`
root (everything sealed to the account in any app), and a leaked signing
key of one app gives the `sig` root (the account's signature in any app).
One root does not give the other: each comes from P by its own one-way step
(`root_private`, HMAC under the kind 8 or 9), and nothing leads from a root
back to P or to the account's signing key on the chain. Therefore:

- a per-app private key never crosses a process boundary: it is made inside
  the vault (the browser's vault frame, the terminal's `vault.wasm`), used
  for the one operation and wiped; a plugin, a page, the supervisor and the
  broker get only the answers of `app-decap` and `app-sign`;
- nothing exports "one app's key", and nothing may be added that does: an
  export of one app's key is an export of the root.

| `ks/` operation (Supervisor's `host` only, `keystore.ts`) | answers |
|---|---|
| `ks/roots { account }` | the two public roots (what the host publishes at the end of a transaction the person makes) |
| `ks/app-public { account, app, roots }` | anybody's two public keys in `app`, from roots read from the directory; `roots: null` (the directory's "no roots") is refused with the code `no-roots`, and nothing is ever answered in a root's place |
| `ks/app-decap { account, app, items: [{ eph, context }] }` | for each one-time key, the secret of ITS box: an HKDF output bound to the network, the account, the app, both keys and the context. Never the shared point |
| `ks/app-sign { account, app, items: [{ digest, context }] }` | ECDSA signatures over a hash that has the network, the account, the app and the context in it: never a signature of anything else |

`context` (at most 256 bytes) is the caller's label: the app's message type
and its schema's version. `expected` (the app's public key the caller made
from the chain's row) turns "this device's passkey is not the one the roots
were made with" into `expected-public-key-mismatch` (the "other passkey"
state; the bridge between passkeys is still not built). At most 256 items a
call. Nobody is asked anything. WHICH APP is Supervisor's word: for a
client plugin's host call (`host::app_decap`, `host::app_sign`:
`rust/psibase_client_plugin/src/host.rs`, served by
`packages/user/Supervisor/ui/src/host/app-keys.ts`) it is the app whose
plugin the broker stamped, and the account is the frame's own user: neither
is an argument. A refusal reaches the plugin as a failure kind:
`vault-locked`, `vault-apart` (the partitioned frame, below),
`other-passkey`. One item whose one-time key is not a point of the curve
refuses the whole call, so a plugin leaves such a box out where it splits it
(`psibase_app_keys::split_sealed`).

**An app's own sub-seed keys, for its client plugin (`ks/own`).** The keys
under an app's sub-seeds (a wallet's: BIP32 on secp256k1 from a 24-word
phrase, `answer.ts` `extended-public` and `sign`) were reached only through
`host:vault` in the older supervisor's frame. `ks/own { account, app,
request }` is the same question from Supervisor's `host` for the app whose
client plugin asked (`host::vault_status`, `vault_xpub`, `vault_sign`,
`vault_names`, `vault_ticket`; `Supervisor/ui/src/host/vault-keys.ts`). It
is answered BY THE SAME CODE as to the app itself, so the keys are the same
keys; `request` is one of `status`, `extended-public`, `sign`,
`list-imported`, `export-ticket`, `import-ticket`, and anything else inside
it is refused (nothing that hands out a secret, nothing of the key store).
The extended key goes back as its 78 bytes. The host answers these only to
the app's own plugin inside a call a page of that same app began: a key
under a sub-seed can hold value outside the network, and nothing is signed
with one because another app called, or because a message arrived. Nobody
is asked anything by the vault, as through `host:vault`.

**Who publishes the roots.** The supervisor's host, AT THE END OF A
TRANSACTION THE PERSON IS ALREADY MAKING, and nothing else: NOTHING SIGNS
UNASKED, and there is no press and no transaction of its own for it
(`packages/user/Supervisor/ui/src/host/publications.ts`;
`packages/user/KeyRoots/APP-KEYS-DESIGN.md`, section 6A). Before a
transaction of the account's from any app's page, the host asks this vault
for `ks/roots` and reads the account's row; where there is none it adds
`key-roots::set(0, 1, enc, sig)` after the actions the plugins built. The
one check (`consent.ts`) admits that action only there and only as these
bytes: create only (`expectVersion` 0: over a row the service does nothing
and the action succeeds, so the person's transaction never fails for it),
the one suite, the two roots this vault says for the account the
transaction is signed as. Other roots on the chain than this vault makes (a
second passkey) are never written over. `key-roots` stays on the denylist
of the check for every page and plugin. Until the account's first
transaction it has no roots. THESE ROOTS ARE THE OLDER ONES: what signatures
are still checked against; sealing reads the account's published keys, not
them. They stop being published when signing moves to the statement key
(section 9A).

**NO APP'S GRANT CARRIES A ROOT, AN APP'S KEY OR P; THE DOCK'S GRANT ALONE
CARRIES P** (`enter/grant.ts`: an app's grant is version 1 with the fields it
had; the dock's is version 2, version 1 and P; `enter/grant.test.ts`,
`dock-grant.test.ts`). IN A BROWSER THAT KEEPS THIS ORIGIN'S DATABASE APART
UNDER EACH TOP-LEVEL PAGE (WebKit), the vault's frame under another site's
page sees none of the vault's own storage. Under an APP'S OWN address it
answers `not-here` with `partition: true` to `ks/roots`, `ks/account-keys`,
`ks/app-pub`, `ks/app-xpub`, `ks/app-decap`, `ks/app-sign` and the key asks:
it has nothing to make a key from. Under THE DOCK it answers them from the P
in the dock's grant, the same to the byte as the vault's own storage does,
and hands P to nobody. `ks/app-public` needs no secret and works everywhere.

WHAT RESTS WHERE, AND FOR HOW LONG. P rests in the vault origin's database
as the browser keeps it under the dock's top-level page: inside the kept
grant, encrypted under a key made there that the browser will not export
(`enter/kept.ts`). No app's script reads that origin's storage. It is
deleted:
- when the dock is logged out (the app's own "Log out", done by Supervisor's
  frame under the dock's page, which asks the vault's frame there `ks/left`):
  at once, and the log-out is not said done unless the vault said so;
- when the account is signed out of the browser on the sign-in page
  (`pk/forget-account`), its vault is locked by its holder or keys are
  destroyed (the account's epoch moves on): nothing is answered from then,
  and the row is deleted when a frame of the vault's next starts under the
  dock's page, or by the next thing asked of one, whatever it is. (Until
  one does, the row is still in the browser's files for that page: encrypted
  under a key the browser will not export, and answered from by nothing.)
- when the account's signing key was replaced on another device ("Sign out
  other devices"): the frame reads the account's present key from the chain
  before it answers from P (asked again after a minute), deletes the grant
  when it is no longer the grant's, and answers nothing where the chain
  cannot be asked;
- 30 days after the grant was made (`PORTABLE_STANDS_S`): the whole grant
  goes, and the visitor is taken through the vault's own page, which places
  a new one.
A dock's grant made before this, or from a vault P was not in yet, has no P:
the frame answers `no-secret` until the dock is entered again, and Home tells
the person the one thing that mends it ("Sign out and sign in again to finish
setting up your keys."). Nothing migrates such a grant.

### When the partition actually occurs (for the owner's choice of (a), (b), (c); nothing of them is built)

How much the paragraph above matters depends on WHEN a browser keeps this
origin's storage apart, and the tree's evidence and the browsers' stated
rules do not say the same thing. Both, with what each rests on:

- **What the tree records as seen.** On Safari itself (26.3.1,
  gofractally/psibase#2376; cited in `Supervisor/ui/src/host/frame.ts`,
  `tables.ts`, `storage-keys.ts`, `remote.ts`): a frame of one
  origin of the network under ANOTHER APP'S page had its own localStorage,
  IndexedDB, Web Locks, BroadcastChannel and SharedWorker; cookies were one
  for all apps' pages. The test kit is written to that: the vault's switch
  (`ui/src/place.ts`) and `FRAMES_PARTITIONED=1` (`e2e/partitioned.mjs`)
  key a frame's storage by its TOP-LEVEL ORIGIN, so `vault.<root>` under
  `notes-x.<root>` is apart from `vault.<root>` under `home.<root>`.
  `Home/ui/e2e/home.mjs` calls that "Safari's rule, and Firefox's"; no
  Firefox run is recorded anywhere in the tree. The tree does NOT record
  the host names of the Safari check.
- **What the browsers say their rule is** (their documentation; NOT
  measured in this tree): Safari, Firefox (Total Cookie Protection) and
  Chromium (115 and later) partition a frame's storage by the top-level
  SITE (scheme and registrable domain), and only for a frame that is
  cross-site. `vault.example.com` under `chat.example.com` is same-site:
  by that rule it is NOT partitioned, in any of the three.

The two fit together only if the Safari check ran where every host is a
site of its own. That is the case on a development network named
`*.localhost`, if Safari takes `a.x.localhost` and `b.x.localhost` for two
sites (cookies being one there agrees with it: a cross-site frame in
Safari gets no cookies at all, so the frames seen were not cross-site for
cookies). If so, the partition seen is an artifact of test host names and
a deployed network on one registrable domain has none of it. That is an
inference, not a measurement, and it is the question that decides the
matter: ONE CHECK ON SAFARI AND ONE ON FIREFOX, ON A NETWORK UNDER A REAL
DOMAIN (open `notes-x` in the dock; "vault-apart" on reading the inbox
means partitioned).

Where the partition occurs under either reading:

- **An app on a domain of its own** (`chat.example.org` framing
  `vault.<root>`): cross-site, partitioned in Safari, Firefox and Chromium.
  The dock (`home.<root>`) framing such an app is not affected; the app's
  own address is.
- **A network whose root is a public suffix entry** (a hosting domain where
  each subdomain is a customer's site): every `*.<root>` host is its own
  site, so every browser partitions, Chromium included.
- **Development names** (`*.localhost`), in Safari at least, by the tree's
  record. In Chromium they are one site: every walk of this tree, and
  `KeyNotes/e2e/key-roots.mjs` on `*.psikeys.localhost`, runs unpartitioned
  unless the switch is set.

Not partition, and often taken for it: Safari deletes script-written
storage of a site the person has not interacted with for 7 days
(`Supervisor/ui/src/device-storage.ts`). The vault then opens again from
the passkey (V = P); nothing sealed to a key root is lost by it.

### Key roots in a terminal (KEYS-DESIGN step 11)

A terminal has no passkey to make the roots from. Signing a terminal in
through the browser (`ui/src/cli-login`) therefore hands it, in the SAME
sealed record as the account's signing key and after the same passkey
prompt, THE ACCOUNT'S VAULT SECRET (`cli-login/terminal-secret.ts`: the P
this passkey makes for the account on this network; the page has just
checked that the passkey is the account's). The owner's ruling: a terminal
is trusted like a browser. Its vault process derives the two roots and the
app-keys master from it, seals and opens the apps' data with it
(`rust/psibase_vault/src/sealing.rs`, this vault's `session.ts` byte for
byte), makes the key of an app's sealed module from it ("Sealed runs", "In
a terminal"), keeps it in memory only and never gives it out
(`KeyRoots/APP-KEYS-DESIGN.md`, section 3). The page says so before the
passkey is asked for.

**The approval is bound to the terminal.** The terminal asks which account
first and shows a 12-letter code made of its one-time key and that account;
the page asks for the account and that code, typed, BEFORE the passkey, and
`cli-login/cli-login-link.ts` `sealForTerminal` (the only sealing the module
gives out) seals to the key in the link only when the code typed is that
key's. A link with somebody else's key has another code than the person's
own terminal shows, and is refused with no passkey prompt. The page shows
the machine name the link carries as the terminal's own claim, shows
nothing inside a frame (it is served with `frame-ancestors 'none'`) or when
another page opened it, and its button is enabled only by its own script.
The exact bytes are in the design page ("Signing in to the terminal client
through the browser").

- **In transit**: HPKE (RFC 9180, DHKEM(P-256, HKDF-SHA256), HKDF-SHA256,
  AES-128-GCM, as the record always was), sealed to the terminal's one-time
  key, bound to that sign-in's nonce, posted to `127.0.0.1` (or pasted).
- **At rest: nowhere.** psicl's vault process (`rust/psicl/src/vaultd.rs`)
  hands the secret to `vault.wasm`, which holds it and the roots it makes
  of it IN ITS MEMORY and has no method that makes a file of them or reads
  one. No file, no passphrase and no keychain entry holds the secret, the
  roots or anything made from them. When
  the vault process ends (told to stop, the machine restarted) they are
  gone (idle, the process does not end: it LOCKS, and holds them only as a
  box sealed under the vault's password; `rust/psicl/README.md`, "The
  vault is locked"): the account's signing
  key unlocks again with its passphrase, and the account's key in an app
  is answered again only after the next sign-in through the browser,
  which hands the secret over anew.
- **In use**: only `vault.wasm` (`rust/psibase_vault/src/roots.rs`, no
  imports) has them. It answers a box's secret or a signature under ONE
  app's key, and seals or opens ONE app's data, or the records of ONE
  sealed module of one app; the app is the broker's
  stamp (`psibase_broker::Broker::app_keys`, `app_seals`,
  `sealed_run_call`), never a module's word. There is no method that gives the secret, a root, an
  app's secret or an app's private key out: a view or a plugin asks the
  cli supervisor (psicl), which asks the vault, and gets bytes.

**What the terminal ends up holding**: on disk, the account's signing
(active) key under its passphrase, as before, and nothing else. In the
vault process's memory, while it lives and until the account is signed out
there: P, the account's vault secret, and what it makes: the master and the
two root private keys with their chain codes, which are the account's key
in EVERY app on this network, present and future, for as long as these
roots are the account's; every app's sealed data and settings, and the
records of every app's sealed modules; and the
wallets could be derived from it (the terminal has no operation that
does). Not the owner key, and not the passkey itself.

**What a stolen key file gives.** The signing key under an offline guess
at its passphrase, as before key roots, and NOTHING of the roots: no file
of the terminal's home is of them. What can read the vault process's
memory while it holds them (the same user's other processes, a debugger,
root) has what the browser's vault has while it is open: everything ever
sealed to the account's key in any app can be opened, what will be sealed
to it can be, the account's app signatures can be forged, its apps' sealed
data and settings can be opened and its wallets derived. REPLACING
THE ACCOUNT'S SIGNING KEY DOES NOT UNDO THAT: the roots come from the
passkey, not from the signing key, and publishing the same passkey's roots
again gives the same keys. Taking it back needs roots that are NOT these
(another passkey for the account, or a root derivation with a counter,
which the suite does not have) and every peer re-sealing: neither is
built. Signing out of the terminal forgets the secret and what was derived from it.

**Tests.** `rust/psibase_vault/tests/roots.rs` (5), `rust/psicl/src/appkeys.rs`
(2), `rust/psicl/src/vaultd.rs` (the secret and the roots are in no file of the home and in no answer), `rust/psibase_vault/tests/sealing.rs`, `ui/src/cli-login/terminal-secret.test.ts`, and end to end
`KeyNotes/e2e/key-roots-terminal.mjs` (the terminal told the account, its
code typed into the page; the note sealed in the browser read in the
terminal, and back).

**Tests.** `src/key-roots.test.ts` (BIP32 vectors 1 to 4; the properties;
what it costs; the shared vectors), `src/key-roots-ops.test.ts` (two
devices; another app; another label; another passkey; a locked vault; who
may ask; never a private key in an answer or a grant; the partitioned
frame). End to end, outside Chat: `packages/user/KeyNotes` (two apps, two
accounts, a second device; `e2e/key-roots.mjs`).

## Sealed runs: data only one module can read

*(The owner, 2026-12-29.)* An app keeps data that only its own code may
read: a masked amount, a private note. The vault seals such data for ONE
wasm module of ONE app and opens it for that module of that app alone. The
app's plugin never holds the key or the opened bytes. It hands the vault
sealed records and gets back what the module chose to say: a balance, a sum,
a yes or no.

The vault approves nothing here and keeps no list of modules. Whether a
person lets a package run is for Supervisor and Home to ask. The vault's one
promise is that **what an app's module sealed is opened only for the same
bytes, run for the same app**: nobody outside the vault can swap the code
that reads it, and no other app reads it by serving the same code.

### The call

`ks/sealed-run`, asked by Supervisor's `host` and nobody else
(`ui/src/keystore.ts`, `ui/src/sealed/op.ts`):

| Member | What it is |
|---|---|
| `account` | whose vault |
| `app` | the app whose plugin asks: Supervisor's word, from the broker's stamp |
| `hash` | SHA-256 of the module's bytes: 32 bytes (a `Uint8Array`) |
| `module` | the module's bytes (a `Uint8Array`); optional, sent when the vault answers `module-needed` |
| `libraries` | the bytes of libraries the module calls (at most four `Uint8Array`s); optional, sent when the vault answers `library-needed` |
| `method` | 1 to 64 of `a-z`, `0-9` and `_`, the first a letter |
| `records` | the sealed records, each a `Uint8Array`; at most 4096 |
| `args` | the public arguments, bytes (a `Uint8Array`) |

The answer is `{ result, sealed }`: the module's public result, and the
records it had sealed, each a `Uint8Array`. Nothing else comes out.

What the vault does, in order:

1. Checks the request. With `module`, it hashes the bytes itself and
   refuses unless that is `hash`. A hash somebody states is taken for no
   bytes but those.
2. Opens the account's vault as `ks/app-decap` does: `locked`, `not-here`
   with `partition: true` and `no-secret` mean what they mean there.
3. Has the runner compile the module, or use the compiled one it holds for
   `hash`. Each of `libraries` is hashed here and compiled the same way,
   kept under the hash of its own bytes. A library the module names that
   the runner does not hold refuses the call (`library-needed`).
4. Makes the key and opens every record. One that does not open refuses the
   whole call.
5. Hands the opened records and `args` to the module, in the runner.
6. Seals each record the module gives back, under the same key, and answers.

A refusal that is about the request is `invalid-input` with `detail.reason`:

| `reason` | What happened |
|---|---|
| `module-needed` | the runner holds no module for `hash`: ask again with `module` |
| `library-needed` | the runner lacks a library the module calls: `detail.package`, `detail.module` and `detail.hash` name it as the module's import does. Ask again with its bytes in `libraries` |
| `not-this-module` | `module` is not the bytes `hash` names |
| `module-refused` | the bytes are not a sealed module (the interface, below) |
| `module-failed` | the module trapped, answered outside its memory, or did not answer in 10 seconds |
| `module-declined` | the module refused; `detail.code` is its own code |
| `not-sealed-here` | record `detail.index` was not sealed by this module for this app and account on this network, or was changed |

### The key and a sealed record

```text
key    = K(P, 15, app, SHA-256(module's bytes))
         derive.ts's K: HMAC-SHA-256 under P of
         u32le(1) || u8(15) || chainId[32] || account u64le || app u64le || hash[32]
record = u8(1) || nonce[12] || AES-256-GCM(key, nonce, plain)
         additional data: "psibase/vault/sealed-run/v1"
```

P is the vault secret from the passkey, so a record sealed on one device
opens on every device that has the passkey. The network, the account, the
app and the module's hash are in the key: the key of another network,
account, app or module opens nothing. A record is 29 bytes longer than what
it holds. The nonce is random: one account can seal about four billion
records for one module of one app before two nonces are likely to meet.

**A changed module is another module.** One byte of difference is another
hash and another key. An app that ships a new build keeps the old file on
its site, under its own name, for as long as records it sealed are to be
opened.

**Only an app reads its own saved data** *(the owner, 2026-12-29)*. The
app's name is in the key: another app that puts the same bytes on its own
site runs the same code, and opens nothing this app sealed. Which app asks
is never a plugin's word: the broker stamps it and Supervisor passes it on.
What a module's result says is still the module's own code to decide, for
the plugin of its app.

### The runner

Sealed modules run in ONE walled frame, `/runner.html`, which the vault's
frame makes at the first sealed run and keeps (`ui/src/frame.ts`,
`ui/src/sealed/`):

```text
Supervisor's page
└─ /frame.html            the vault's frame: passes messages, holds no key
   ├─ worker              the vault's core: holds the key, opens and seals
   └─ /runner.html        sandboxed: no origin, no storage, no network
      └─ worker           compiles the module and runs it
```

- The two workers talk over a channel that only they hold. The vault's
  frame passes one end to the runner's page and reads nothing that crosses.
- The runner's page takes that one port from the vault's frame directly
  above it and from nothing else, once.
- Each call runs in a fresh instance, whose memory is wiped when the call
  is over. So does each library the call uses. Nothing is kept from one
  call to the next, so one account's records are never in memory with
  another's.
- The runner keeps the compiled modules it used last, at most 16, under the
  hashes the vault's worker computed. A library is one of them: one
  compiled copy serves every module, of every app, that names its hash.
- One request is with the runner at a time. A module that does not answer
  in 10 seconds is stopped by destroying the runner; the next call makes a
  new one. The page is not blocked meanwhile: the module runs in a worker.
- The runner is destroyed when an app is logged out, when a person signs
  out, and when a sealed run finds the account's vault locked.

### The sealed module's interface (version 1)

This is all a module needs to do to be run. An example in Rust is
`examples/sealed-sum`.

```text
imports: sealed.random(ptr: u32, len: u32)     fills len bytes at ptr
         "lib:<package>/<module>@<hash>".run    a library's `run` (below); no other import is allowed
exports: memory                                the module's one memory; it states its most pages, at most 256 (16 MiB)
         alloc(len: u32) -> u32                a place for len bytes; 0: no room; there is no free
         version() -> u32                      1
         run(method_ptr: u32, method_len: u32, input_ptr: u32, input_len: u32) -> u64
result:  (ptr << 32) | len of the output
         a refusal: ptr = 0, and len = the module's own code (not 0)
input:   u32le(count) || count x (u32le(len) || opened record) || arguments
output:  u32le(count) || count x (u32le(len) || record to seal) || public result
```

- No start function, and no import but randomness and libraries: a module
  with either is refused before any of it runs.
- The method's name and the input are written into memory the module gave
  from `alloc`. The output is read from the module's memory.
- A module is at most 8 MiB. The input (the count, each opened record after
  its length, the arguments) is at most 4 MiB, and so is the output.
- The module decides what its result says. The opened records are the
  module's to read; what leaves is only what it puts in the output.

### A library a module calls

*(The owner, 2026-12-29.)* Code that many apps need, such as a prover, is
published once as a module, and each app's own module calls it. The app's
module stays small: its own rules about what may come out. A library is an
ordinary sealed module of the interface above that imports nothing but
`sealed.random`. One level: a library calls no library.

```wat
(import "lib:range-proof/prove@9f2c…64 hex in all…" "run"
        (func $prove (param i32 i32 i32 i32) (result i64)))
```

```rust
// The line with the hash can be written by a build script that hashes the file.
#[link(wasm_import_module = "lib:range-proof/prove@9f2c…64 hex in all…")]
extern "C" {
    #[link_name = "run"]
    fn prove(method: *const u8, method_len: usize, input: *const u8, input_len: usize) -> u64;
}
```

- **The import names the library by the whole hash of its bytes.**
  `<package>` is the app whose site has the file,
  `/client/sealed/<module>.wasm`; `<hash>` is its SHA-256, 64 of `0-9` and
  `a-f`. The package and the name say where the bytes are fetched; the
  hash says which bytes run. A module names at most four libraries.
- **The key does not change**: the account, the app, and the hash of the
  module that was run. That module's bytes hold its libraries' hashes, so
  its own hash fixes them too: a library cannot be swapped without changing
  the module, and a changed module opens nothing.
- **A library gets no key and no records.** It is handed the bytes the
  module passes and answers bytes. The runner frames nothing for it: what
  the two say to each other is theirs to define.
- **The call** has `run`'s own shape. The module passes a method's name and
  an input, both in its own memory. The runner copies them into the
  library, runs the library's `run`, and copies the answer into memory it
  asks of the module's `alloc`. The module gets `(ptr << 32) | len` of that
  copy. A library's refusal comes back as it is: `ptr` 0 and the library's
  code. An answer of no bytes is `ptr` 1 and `len` 0, and nothing is
  written.
- **A library that fails, fails the run** (`module-failed`): a trap, an
  answer outside its memory or over 4 MiB, no room, a refusal without a
  code. So does a module that hands a library what is not within its own
  memory, more than 4 MiB, or a method that is none.
- A library has one instance for a run, made when the run first calls it.
  The 10 seconds are the whole run's.

### From a plugin

A plugin calls `psibase_client_plugin::host::sealed_run(module, method,
records, args)`. The module is a file of the plugin's own app's site,
`/client/sealed/<module>.wasm`. Supervisor fetches the file, names the app
and the hash of the bytes it fetched to the vault, and sends the bytes when
the vault asks (`Supervisor/ui/src/host/sealed-run.ts`). The broker lets
only a plugin ask, for what its own app's view asked it or it does by itself
(`rust/psibase_broker`, `sealed_run_call`). The answer is `{ declined,
result, sealed }`: a module's own refusal is an answer (`declined` is its
code), not a failure.

**A module that another package publishes** *(the owner, 2026-12-29)*: code
that many apps share, kept once. A plugin calls
`host::sealed_run_shared(package, module, hash, method, records, args)`.
Supervisor fetches `/client/sealed/<module>.wasm` from `package`'s site and
hands it on only if its SHA-256 is `hash` (64 of `0-9` and `a-f`, as
`sha256sum` prints it). Another package's code has no other name: its
publisher could otherwise change what runs over the app's new secrets. The
vault's call is the same one, and `app` is still the app whose plugin asks.
So the key is the asker's: the publisher's own app, or any other app that
runs the same bytes, opens nothing of it. The runner keeps one compiled copy
of those bytes for every app that names them. What comes out is whatever
the module's methods say: an app that needs rules of its own has a module of
its own, which calls the shared code as a library (above).

Where the vault answers `library-needed`, Supervisor fetches the library
from the package the vault names, hands the vault its bytes only if they
have the hash named, and asks again: one round a library.

### In a terminal

`psicl` answers the same two calls, by the rules above as they are written:
the key, a record, the module's interface, a library, every bound, and each
refusal's reason and words.

```text
a plugin ─ sealed_run ─> the broker ─> psicl ─────────────> the vault process (`psicl vault serve`)
                         stamps the    fetches the file,     checks the bytes are the hash's,
                         app           names app and hash    runs the module (wasmtime)
                                                             └─ vault.wasm: makes the key, opens, seals
```

- **Who does what.** `psicl` is the supervisor here
  (`rust/psicl/src/sealed_modules.rs`: what `Supervisor/ui/src/host/sealed-run.ts`
  does, with its words for a plugin). The vault process runs the module
  (`rust/psicl/src/sealed_run.rs`) and asks `vault.wasm` to open and to seal
  the records (`rust/psibase_vault/src/sealed_run.rs`, its methods
  `sealed-open` and `sealed-seal`). The key is made, used and wiped inside
  `vault.wasm`, and no method answers it. The vault process holds the opened
  records while the module runs, as the browser's worker does, and
  overwrites them after.
- **The same secret.** The key comes from P, which a terminal has only from
  a sign-in through the browser ("Key roots in a terminal"). With it a
  record sealed in the browser opens in the terminal, and the other way. A
  terminal signed in with a key file has no P: a sealed run there fails
  `vault-locked`, in words that say to sign in through the browser. P is in
  the vault process's memory only: when that process ends, sealed runs fail
  the same way until the next sign-in through the browser.
- **The runner is the vault process.** A call runs in a wasmtime instance
  of its own, and so does each library it uses. The 16 compiled modules
  used last are kept, in memory only. A run that does not answer in 10
  seconds is stopped where it is: the process goes on, and keeps its
  compiled modules.

What is not the same as in the browser:

| | Browser | Terminal |
|---|---|---|
| The module's file | fetched once and kept by Supervisor until the app is forgotten | fetched at every call |
| A file that is not wasm | handed to the vault, which refuses it (`module-refused`) | refused by `psicl` as a file that could not be fetched |
| A locked vault | `vault-locked` | `host`, with the words of a locked terminal vault (`psicl vault unlock`) |
| A library's package | any app's name | not a name that begins with `x-` (`psibase_broker::valid_app`) |
| The tables of one run | the engine's own bound | 10,000,000 entries, the module's and its libraries' together |
| Compiling a module | at most 10 seconds, apart from the run's 10 | no bound in the vault process; `psicl` waits 30 seconds for the whole call |
| While a module runs | the page and the vault's frame go on answering | the vault process answers nothing else |

Which bytes are valid wasm is each engine's to say (V8 or JavaScriptCore
there, wasmtime here). A module built for the interface above, as
`examples/sealed-sum` is, uses nothing they differ in.

### What is tested, and what is not built

- `ui/src/sealed/*.test.ts` and `ui/src/sealed-run-ops.test.ts`: the key,
  a record, the module checks, the runner, a module's call of a library,
  and the call against the real store. Another module, app, account or
  network, and a changed record, each open nothing.
- `rust/psibase_vault/tests/sealed_run.rs`: the terminal's key and record,
  against the key written out as `sealed/records.ts` makes it; the packing;
  what is read from a module's bytes. `rust/psicl/src/sealed_run.rs`
  (`tests`): the interface, one run, libraries, the 16 kept, the 10 seconds,
  the tables, and one sealed run with the vault's code, each bound at its
  edge. `rust/psicl/src/sealed_modules.rs` (`tests`): from the broker's stamp
  to the vault's code, the module's file from a `--dev` site; a shared
  module; a library; every refusal's words. `rust/psicl/src/driver.rs` and
  `vaultd.rs`: a plugin's call through the runtime's binding; a locked
  vault; the idle time; a frame of the most bytes; and, where
  `PSICL_VAULT_WASM` names the built `vault.wasm`, the records of a run
  opened and sealed by it, and a sealed run asked of the vault process over
  its socket (below). All in ctest `rs-test-terminal`. The module's test kit
  (`rust/psibase_vault/tests/sealed_kit`) makes the same bytes as
  `ui/src/sealed/wasm.testkit.ts`.
- `e2e/sealed-run.mjs`: the built pages in Chromium and WebKit, run by hand.
  It is a harness, not a chain: a local server stands in for the node. It
  serves `ui/dist` with the headers the node sends a site's file and the
  policies word for word from `site-settings/`, under `vault.<root>`,
  `supervisor.<root>` and `home.<root>`; a page at `supervisor.<root>`,
  framed by one at `home.<root>` as Supervisor is by the dock, stands in for
  Supervisor and talks to the real frame. No passkey and no account exist:
  `e2e/sealed-run-seed.ts` makes an unlocked vault in the frame's own
  storage with the vault's own functions. Every step prints "ok" or "FAIL".

  ```sh
  (cd packages/user/Vault/ui && yarn build)
  cargo build --release --target wasm32-unknown-unknown --manifest-path examples/sealed-sum/Cargo.toml
  PLAYWRIGHT_FROM=<a directory with playwright-core in its node_modules> \
      yarn node packages/user/Vault/e2e/sealed-run.mjs chromium webkit
  ```

  **The two vaults on each other's records.** With `SEALED_RUN_TERMINAL`
  naming the program of `psicl`'s own tests, the walk also hands what this
  vault sealed to a terminal's vault, and opens what the terminal's sealed:
  by the app's own module, by a shared module's run, and by the example
  module. Another account, another app and a module one byte apart are
  refused on both sides.

  ```sh
  (cd rust && cargo test --no-run -p psicl --bin psicl)     # prints the program's path
  SEALED_RUN_TERMINAL=<that path> PLAYWRIGHT_FROM=<as above> \
      yarn node packages/user/Vault/e2e/sealed-run.mjs chromium
  ```

  The browser's half is the walk above. The terminal's half is `psicl`'s
  code from the broker's stamp to the vault's code
  (`sealed_modules::tests`, the test the walk names), with P taken in from
  the record a sign-in through the browser hands a terminal: made by
  `cli-login`'s own functions (`e2e/sealed-run-terminal.ts`) and read by the
  sign-in's own reader. Not in it: a passkey, the sign-in page and its
  sealing to the terminal's one-time key, a chain, a signing key, and the
  vault process's socket (a test of its own, below).
- **Not run on a chain**: no real plugin has called `sealed_run` through a
  node yet.
- **Two implementations of one rule.** The key, the record's form, the
  module checks and the bounds are held twice: in TypeScript here
  (`ui/src/sealed/`) and in Rust for the terminal (`rust/psibase_vault`,
  `rust/psicl`). The Rust carries a note where a function is the other's
  mirror, the tests on each side pin the same bytes, and the walk above
  runs the two on each other's records. `rust/psibase_vault/src/sealed_run.rs`
  has no imports and builds for wasm: this vault could take the key, the
  record, the packing and the module's first check from it. That is not
  done.
- **Through the vault process's socket, in one test**
  (`rust/psicl/src/vaultd.rs`, `tests`): the process's own `serve` runs in a
  thread of the test on the built `vault.wasm`, and is asked over the home's
  socket as `psicl` asks it. A module it does not hold is asked for, sent
  and run; the record it sealed opens on a second connection; one call
  sends a module of the most bytes with the most bytes a call wraps;
  another account is refused; told to stop, it ends and leaves the keys'
  files and the lock's. The terminal's other tests ask the process's code in
  their own thread. Not run: a sealed run asked of a separate
  `psicl vault serve` process, which happens first on a chain, with a real
  plugin.
- A browser that keeps the vault's storage apart under each site answers a
  sealed run as it answers `ks/app-decap`: only under the dock's pages.

## What the vault depends on outside its own origin

The vault's pages ask their own host for these things, and nothing else:

1. `/common/chainid`, the chain's id (the keys are derived for one chain).

2. `/proxy/auth-sig/pql`: what the chain says of an account now, its state
   and its two keys with their numbers. One function asks for it
   (`ui/src/cli-login/chain-record.ts` `readRecord`), and **four places call
   it**: the terminal hand-off (`/cli-login.html`,
   `ui/src/cli-login/page.ts`), which this item is about; the page on the
   way into an app (`/grant.html`, `ui/src/enter/page.ts`); the vault's own
   unlock and a sign-up's passkey (`/passkey.html`,
   `ui/src/passkey/page.ts`); and the vault's worker where it works from
   the dock's grant (`ui/src/keystore.ts` `chainKeyOf`). The last three are
   item 5.

   Before it hands a key to a terminal, the hand-off page reads the record,
   so that the key handed over is the one the chain names and not whatever
   this browser happens to keep. It asks a prepared query: the text
   `ui/src/queries/record.graphql`, compiled when the page is built against
   the schema the service publishes (`packages/system/AuthSig/schema.bin`),
   with the account's number after it. The text asks the whole record (it is
   the one text of the record the pages have); the hand-off uses the state
   and the two keys with their numbers:

   ```graphql
   query ($name: AccountNumber!) { account(name: $name) { … } }
   ```

   That is the query `account` of auth-sig's query service,
   `packages/system/AuthSig/src/RAuthSig.cpp`, asked at the address the
   service takes a prepared query (`POST /pql`). The answer is packed bytes,
   read by the one reader of the record the pages have
   (`ui/src/auth-record.ts`).

   Every one of the four depends on that query being **readable without a
   session** through the proxy on the vault's host. The node hands a proxied
   request to the other service as from nobody, and it takes a proxied
   request only from a browser that carries the network's visitor cookie
   (`__Secure-VISITOR`, which a browser has once it has signed in to
   anything on the network); a browser without it is answered 401.

   **This is a present fact, not a promise.** The chain's content is private
   by default, and what auth-sig answers a reader with no session may be
   narrowed. If it is, and what is then answered is a refusal or a failure,
   the hand-off stops working until it is given another way to learn the
   account's present key, and the other three do what item 5 says of a read
   that fails. An answer narrowed to "no such account" is to the one
   function that asks an answer and no failure: `readRecord` gives nothing
   for the name and does not throw. The hand-off says that there is no
   account of that name and hands over nothing. The vault's worker deletes
   the dock's grant (`ui/src/enter/kept.ts` `vaultSecretKept`). A sign-up's
   passkey forgets the signing key kept beside a marked vault and starts
   that vault again (`ui/src/passkey/page.ts` `mayStartAgain`). What
   `/grant.html` and the vault's own unlock do with that answer differs by
   road, and is said with each in item 5. Not every road of those two stops
   on it: `/grant.html` goes on with a vault without the mark and a key
   that are kept here, and with such a vault that its own passkey opens;
   and the vault's own unlock, at a locked vault without the mark whose
   secret is held from its backup file, gives what is held to a passkey
   that says the account. Each does there what it does where the record
   could not be read. The hand-off does not
   become unsafe: if the read is refused or fails in any way (401, 403, a
   server error, the request not arriving, the service refusing the
   question, bytes that are no answer to it), the page says so in words,
   asks for no passkey and hands over **nothing**. It never falls back to
   the key the vault keeps.
   `ui/src/cli-login/chain-record.test.ts` holds this for the reader, each
   way, on the service's own bytes
   (`packages/system/AuthSig/test/vectors/record-pql.json`); the steps "the
   account's record cannot be read (…)" of
   `packages/user/Supervisor/ui/e2e/cli-login.mjs` hold it for the page where
   the node's answer is a status, a request that does not arrive, or a body
   that is no packed answer.

   Where the record is read, the page hands over the key only if what the
   approval is given with (the passkey, or the secret key typed in its place)
   makes both keys the record names. `ui/src/cli-login/page.test.ts` holds
   that comparison by running the page with the read stood in for: what
   makes neither key, or one of the two, is refused in the page's words for
   it, and so is a name with no record; nothing is posted to the terminal,
   no signing key is kept, the vault's record is as it was and the note that
   a terminal was handed the key is not written. And the other way, for the
   account's first keys and for keys of other numbers: the passkey that
   makes both keys is taken, and the record posted opens with the
   terminal's key to the signing key of those numbers.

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

5. `/proxy/auth-sig/pql` again (item 2), from three more places. None of
   them takes a key from the answer. Where one of them compares a key, it
   is the **signing** key the record names, with the one kept here or with
   the one that what was given makes for the record's numbers
   (`ui/src/passkey/whose.ts` `whoseIs`). None of the three compares the
   owner key: the hand-off alone compares both (item 2). And two of their
   reads compare no key: the look before the vault's own unlock asks only
   whether the node refused the read (`ui/src/passkey/ops.ts` `beginUnlock`,
   `refusedFirst`), and a sign-up's passkey asks only whether there is a
   record for the name (`mayStartAgain`).

   A NEW account's passkey on the sign-in page's road (`create`, `new=1`)
   asks the node one thing more, at the vault's own host and of nobody's
   record: `GET /common/account-exists?name=<name>`
   (`ui/src/passkey/name-asked.ts`), BEFORE the device is asked. The node
   answers it to anybody, with the bare word `true` or `false`. Only the
   plain `false` goes on to the device; `true`, and anything that is
   neither, ends the visit with no passkey and no vault made, and the tab
   goes back with the failure mark and one word that says why
   (`pk_cause`). That answer stands in the record's place for
   `mayStartAgain` on this road: a new person is nobody to the node yet,
   and the record is not theirs to read.

   "The node refused the read", here and below, is an answer of status 401
   and no other: what the node answers a browser it does not know (item 2;
   `ui/src/cli-login/chain-record.ts` `NotSignedIn`, `readEnded`). Any
   other status that is not a success, a request that does not arrive, and
   bytes that are no answer to the question are to the three a read that
   could not be made. `/grant.html` and the vault's own unlock tell the two
   apart. The vault's worker and a sign-up's passkey do not: a refusal is
   to them a read that could not be made.

   The status is all that is read of such an answer: `readRecord`, which
   the hand-off and these three share, looks at no header and no body of
   it. A 401 is so taken for the node's own, whoever on the way answered
   it, and what a page then says of this browser not being signed in, and
   the way on it then offers, rest on that status alone.

   - **`/grant.html`** (`ui/src/enter/page.ts` `ownCopy`), in the first step
     of every visit on the way into an app. A signing key kept here that is
     not the one the record names is forgotten, and the vault's secret is
     then taken in hand only with what the account's passkey unlocked. A
     vault that carries the mark of a new account's making gives its secret
     only once the record names the key kept beside it. Where no vault of
     the account is kept here, one is made only with a passkey that makes
     the signing key the record names. Where the record cannot be read: a
     vault and a key of the account's own are used as they are kept, and the
     key numbers the sign-in page passed in the address stand in for the
     record's; at a marked vault the page says that the account could not be
     checked and asks for no passkey; and where no vault is kept and the
     node refused the read, the page says so before a passkey is asked for.
     Where the record was read and names no such account, a kept key is not
     forgotten either, and a vault without the mark is used with it as they
     are kept. On the way by the passkey that answer says nothing of whose
     the passkey is, and nothing of that is judged. The key numbers in the
     address stand in for the record's, as where the record could not be
     read; where the address does not carry both, the page stops there,
     takes nothing of the passkey and says that no key controls the name.
     With both, a vault kept here without the mark is opened by a passkey
     that opens one of its wrappers, the signing key that passkey makes at
     those numbers is kept, and the visit goes on (`ui/src/passkey/ops.ts`
     `adopt`, told that nobody found the passkey to be the account's).
     Nothing else is opened on that answer: a passkey that opens no wrapper
     is given none, at an open vault and at a locked one; a vault that
     carries the mark is not opened, whatever the passkey opens; and where
     no vault is kept none is made, and what is held from a backup file
     stays held. In each of these no key is kept, and the page says that no
     key controls the name.
     One road goes on whatever the read answered, and says nothing of it:
     where no vault of the account is kept here and the address carries
     the word that the account signed in from a key file (`keyfile=1`; the
     page has the address's word alone for it), the page asks for no
     passkey, hands nothing over and goes back with no word of an error
     (`ownCopy`; `start`, `leave`). It does so on a record, on "no such
     account", on a refusal and on a read that could not be made alike.
     The read is made first, and a signing key kept here that the record
     does not name is forgotten as on every visit; but the stop for a
     refused read where no vault is kept, and the stops for a name with no
     record, stand after this road, so such a visit is told neither that
     this browser is not signed in nor that no key controls the name.
   - **`/passkey.html`** (`ui/src/passkey/page.ts`). The vault's own unlock
     reads it once in each try, before anything is asked of the person,
     where this browser keeps no vault of the account and holds nothing from
     its backup file: a refusal is said at once. It reads it again with what
     was used in hand (`ui/src/passkey/ops.ts` `openOwnWith`) wherever the
     opening needs the chain's word on whose that is: no vault is kept here;
     the vault carries the mark of a new account's making; or what was used
     opens none of the wrappers of a vault that is open, or whose secret is
     held from its backup file. Where that read fails nothing is opened or
     made by the chain's word. At a vault that carries the mark, and at one
     that is open, that ends the opening with nothing taken. Where no vault
     is kept here, or the vault kept has no mark and is locked, one thing is
     still taken: a secret that is held from the vault's backup file, by a
     passkey that says the account. Where that read is answered "no such
     account", three of the four roads open nothing: at a vault that carries
     the mark, at one that is open, and where no vault is kept here, nothing
     is opened, made or taken and no wrapper is added, whatever what was
     used says of itself; where no vault is kept, a secret held from the
     vault's backup file stays held. The page says that no key controls the
     name, and offers no other try. The fourth road takes that answer as it
     takes a record that could not be read: at a vault that has no mark and
     is locked, whose secret is held from its backup file, a passkey that
     says the account takes what is held
     (`ui/src/passkey/whose.ts` `mayTakeHeld`). What is held is
     checked against the vault's record before a wrapper is added: where it
     is that vault's, the passkey is given a wrapper beside the ones that
     are there and the vault is opened (`ui/src/session.ts` `openWith`).
     Where it is not that vault's, or the record keeps no check value, no
     wrapper is added and the vault's record is as it was; but what was
     held is gone: it is deleted from storage as it is taken, before the
     check is made (`ui/src/store.ts` `takeRestore`), and nothing holds it
     again. That is so wherever this unlock takes what is held at a vault
     that is kept, on this answer, on a record and on a read that failed
     alike. (The vault's own page holds a secret for a vault that is kept
     only once it opened that check, and holds one unchecked where no
     vault is kept, `restoreVault`; the check at the unlock is made again
     whatever that page found.) The page then says what it says where
     nothing was held, that the vault was not opened, and nothing of the
     file that was given. After a passkey it offers the vault's backup
     file once more, at the vault's own page, where the record it read as
     the unlock began keeps a check value, and only the way back, where
     its address carries one, where the record keeps none; after a typed
     secret key it offers the next try at once
     (`ui/src/opened-with-words.ts` `ownUnlockSays`).
     On the fourth road, what does not say the account takes nothing, what
     is held stays, and the page says that no key controls the name; a
     secret key typed in a passkey's place says no account at this unlock.
     And a sign-up's passkey reads it (`mayStartAgain`) where a marked
     vault and a signing key of the name are kept here already: that vault
     is started again only if the record was read and there is no such
     account. (On the sign-in page's road for a new account the chain has
     already said that the name is no account's, before the device was
     asked, and the record is not read.)
   - **the vault's worker** (`ui/src/keystore.ts` `chainKeyOf`;
     `ui/src/enter/kept.ts` `vaultSecretKept`), under the dock's pages in a
     browser that keeps the vault's storage apart under each site: before
     the vault secret in the dock's grant is used, the account's present
     signing key is read, and asked again after a minute. A grant whose key
     the record no longer names is deleted; where the record cannot be read,
     nothing is answered.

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
