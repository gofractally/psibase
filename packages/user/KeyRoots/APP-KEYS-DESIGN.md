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
  filling of "?", and "each label a step of its own" follows from it. The numbers 32 (labels a session, bytes a
  label) and 8 (published labels an account an app) are ours.
- AN APP'S OWN EXTENDED KEY put to a use ("a wallet's receiving addresses"): his sentence covers asking for one;
  no use of one is his.
- `app_secret` (a lasting symmetric secret handed to a plugin): nothing of his covers it. **WAITS** (4).
- The terminal's "encryption root" read as M, and its "active root" as the account's active key. **WAITS** (5).
- Tables, versions, the queries' names, the service's name.

### The vault's interface (a client plugin's host calls; the app is the broker's stamp, never an argument)

| Call | Answers | State |
|---|---|---|
| `app_pub(label)` | the 33-byte public key of this app's plain key under `label` | built in the vault |
| `app_xpub(label)` | the 65-byte extended public key of this app's extended key under `label` | built in the vault |
| `app_decap(key, expected, items[{eph, context}])` | each box's 32-byte secret. `key`: this app's plain key under a label, a child of this app's extended key under a label, or this app's first-contact child | built in the vault |
| `app_publish(kind, label)` | QUEUES that key's row: it rides the person's next transaction from this app's own page (section 6A). Answers `published`, `pending`, `other-passkey`, `full` or `no-vault`, at once | ruled (1); to build in milestone 3 |
| `app_secret(context)` | 32 bytes of the app's own | **WAITS** (4): no operation answers it |
| `app_sign(...)` | as on claude/land, untouched | **WAITS** (2): section 8 |

### The rows (service `key-roots`; written by the account alone; read by any signed-in account)

| Table | Key | Holds |
|---|---|---|
| `Account` | account | version, suite, the first-contact extended public key (65 bytes) |
| `AppKey` | (account, app, kind, label) | the key (kind 1: 33 bytes; kind 2: 65) |
| `Count` | account | how many `AppKey` rows the account has (the cap of 64) |

No history table, no time of setting, no query by version for these rows: nothing reads them (a replaced
ENCRYPTION key is used by nobody again: senders seal to the present one, the receiver's vault derives the old
private key itself, a box carries no version). `set_at` would tell every signed-in account WHEN a person first
used an app, for no reader. The two key roots' own row and history (`Roots`, `History`) stay as they are until
signing is ruled.

## 2. Derivation, exactly

The tree's own pattern, from `packages/user/Vault/ui/src/derive.ts` and `passkey/account-keys.ts`:

```
H(purpose, fields…)   = SHA-256( u32le(2) || u8(purpose) || chainId[32] || fields… )                account-keys.ts
K(key, kind, fields…) = HMAC-SHA-256( key, u32le(1) || u8(kind) || chainId[32] || account u64le || fields… )  derive.ts
root  = H(1, passkey PRF output)       owner = scalar(H(3, root, account, ownerSeq))     active = scalar(H(4, owner, …))
P     = H(8, root, account)            the vault secret from the passkey; V of every vault made since 2026-12-10
```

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

- `scalar()` and the counter are account-keys.ts's: the 32 bytes as a big-endian number, the counter from 0 until
  `1 <= d < n` (rejection, not reduction). Curve: secp256k1. Public keys: compressed SEC1, 33 bytes.
- `app` is the app's account NUMBER (`psibase::AccountNumber`), not its text. `label`: 1 to 32 bytes of
  `[a-z0-9][a-z0-9._-]*`, chosen by the app, meaningful only under ITS extension.
- A LABEL AND ITS KIND. The plain key and the extended key under one label are two unrelated keys (kinds 12 and
  13). CHOSEN: the kind is part of a row's key, `(account, app, kind, label)`, so both may exist and neither is
  refused; there is no "first asked wins" state to keep.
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
  prefix (`VAULT_SUITE`, `u32le(1)`) and `ACCOUNT_SUITE` do not move.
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

**The terminal** (his words: it "may get the two active and encryption roots... it can act the same as home
without a login to browser per level"; in memory only; nothing on disk). PROVISIONAL, **WAITS** (5): the
"encryption root" is M and the "active root" is the account's active key, which a terminal is already handed.
Plainly:

- M plus the active key is EQUAL to his "active and encryption roots" for decryption: every app's sealed messages
  and files, and first contact.
- It is LESS THAN HOME in a browser: no wallet seeds and no settings keys (both come from P). "Act the same as
  home" holds for sealed messages and files; a terminal cannot read an app's node-stored settings or use a vault
  wallet. The other answer is to hand it P: truly the same as Home, and a terminal's memory then holds the wallets.
- A key that signs statements would be a THIRD, NAMED item of the hand-off, never something M quietly gives.
  (Today's hand-off carries the `sig` root; it stays until signing is ruled.)

The hand-off's payload is made in ONE place on each side (the vault's `cli-login` module that writes it, the
terminal vault's `Handed` that reads it), so another ruling is a small change. clpsi's vault process holds M IN ITS
MEMORY ONLY, derives per app, per call, for the app the broker stamps, and has no method that gives M, an extension
or a private key out. EXPORT IS ALWAYS MASTER-LEVEL MATERIAL: nothing exports one app's extension.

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

1. A's plugin asks the directory `keysOf([B], X, plain, "enc")` (one query). It answers, an account: B's `AppKey`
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
AppKey   { account, app, kind: 1 plain | 2 extended, label, key }    pk (account, app, kind, label)
Count    { account, app_keys: u16 }                                  pk account
publishAccount(suite, firstContact)
publishAppKey(app, kind, label, key)
removeAppKey(app, kind, label)
```

- WHO MAY WRITE: the account, `get_sender()`, in a transaction it signs. No sponsor path. Every key is checked to
  be a point of the curve; lengths; the label's form.
- THE TWO `publish` ACTIONS ONLY CREATE, AND NEVER ABORT FOR WHAT THE CHAIN ALREADY HOLDS. They ride in the
  person's own transaction (section 6A), so a refusal would take the person's transaction down with it:
  - no row: the row is written;
  - the SAME row is there: nothing is done, and the action succeeds;
  - ANOTHER key is there (another passkey's device got there first): nothing is done, and the action succeeds.
    The device learns it the next time it reads the row (`other-passkey`), as with the roots today;
  - the account is at a bound (8 labels an app; 64 `AppKey` rows in all): nothing is done, and it succeeds. The
    device reads `full` afterwards.
  They abort only for arguments that are not what the service takes (a key that is no point, a bad label, a wrong
  suite): the host never sends such a thing, having checked the form and taken the key from the vault.
- NOTHING REPLACES A ROW. An `AppKey` is replaced by `removeAppKey` and a new publication (so it has no version).
  The `Account` row keeps `version` (1) for the one replacement that is known to come, a passkey change, whose
  action is not written until question 3 is answered.
- `removeAppKey`: the account's own, sent from Home's account panel (not built with the service). The storage it
  frees is credited to the account that removes it, as everywhere.
- `key-roots` stays on the denylist of `Supervisor/ui/src/host/consent.ts`: no page or plugin can have any of
  its actions signed. The ONE exception is the pinned suffix of section 6A, which the host adds itself.
- Sealing to ONESELF needs no row: `app_pub` answers the key and the plugin seals to it (Files' file keys).
- QUERIES (pql only): `account(account)`, `keysOf(accounts <= 64, app, kind, label)`. Each entry has a `state`:
  `key`, `first-contact` (no row for this app), `no-keys`, `no-account`.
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

### Pending publications

The supervisor's host (`/host.html`, `host/host.ts`) holds, for the signed-in account, a list of PENDING
publications. It is in memory only: nothing is lost with it, because each entry is made again from the vault.

- THE ACCOUNT ROW is pending from the first moment a host of the account can ask the vault (`ks/account-keys`)
  and reads no `Account` row. It rides the account's NEXT TRANSACTION OF ANY KIND from any page.
- AN APP'S ROW is pending when that app's plugin calls `app_publish(kind, label)`, and only if the call chain was
  started by a view of the SAME app (`origin == app`, as `vouch`): a dependency's plugin cannot queue. It rides
  the next transaction THAT APP'S OWN PAGE causes (the page's app, as the check knows it from the origin, equals
  the row's app): for Chat, the first message sent.
- `app_publish` never waits and never sends. It answers what is true now: `published` (the row holds this vault's
  key), `pending`, `other-passkey` (the row holds another key), `full`, `no-vault`. A plugin calls it every time
  it starts: that is the whole queue's persistence.
- What a device has learnt is kept as today's roots marker is (`same`, or `other` for a day), so a page that has
  nothing pending loads no vault and reads no row.

### How the action is appended (verified on this branch, which has land's code at 36d5e00103)

A plugin's transaction passes four places, and the first three each run `consent.ts` on the PACKED bytes:

1. `rust/psibase_broker` fixes the list: the fuel prefix, the plugin's actions, `under` / `joined` / evidence.
2. `host/host.ts`, `case "submit"` (line 821): builds `SubmitRequest`, runs `checkSubmit` (871), then
   `deps.submit`.
3. `host/frame.ts`, `sign` (185): builds `HostTransaction`, runs `checkSubmit` again (218), hands it to
4. `supervisor.ts`, `hostSubmit` (1395): freezes its own copy, runs `checkHostSubmit` (1319) a third time,
   feeds each action to the `transact` plugin as its own service's, and where the bytes leave compares the signed
   transaction with what was checked, action for action and byte for byte (`whyNotSigned`, 1467). Nothing is
   added after the check.

`key-roots` is in `DENIED` (consent.ts:390), so nothing can carry its actions today. THE CHANGE, in the same
form as the fuel prefix:

- NO COUNT IS CARRIED. A count would be the sender's claim. Each of the three checks FINDS the suffix itself,
  from the packed bytes: it walks back from the last action while the action is `key-roots`'s and its method is
  `publishAccount` or `publishAppKey`. That run is the suffix; it is then held to the pinned shape below, or the
  transaction is refused. The host adds the actions in `host.ts` between building `actions` and the first check,
  so all three checks and the last comparison see one list that already has them; `SubmitRequest` and
  `HostTransaction` gain no field.
- `checkHostTransaction` sets the suffix aside exactly where it sets the prefix aside:
  `rest = actions.slice(fuel, actions.length - suffix.length)`, and `rest` must not be empty (a publication never
  travels alone by this path). EVERY branch reads `rest` only, so each keeps its rule untouched: OWN ("every one
  is the page's"), STANDING ("every one is s's"), JOINED, and the file store's pinned shape
  (`appFolderShape(rest, page)`: "the LAST is setAppPath" is the last of `rest`). No suffix is recognised for a
  page of `key-roots` itself (its own page sends its own actions as OWN, whole).
- WHO PUT THE ACTIONS THERE IS NOT WHAT THE CHECK RESTS ON, as with fuel ("whatever is marked as fuel must
  conform"): whatever ends a transaction and is a `key-roots` publish action must be the shape, for this page's
  app, with the vault's own key. Something else that managed to add one could only publish the true key early.
- THE SUFFIX'S PINNED SHAPE, from the bytes alone:
  - at most 1 `publishAccount` and then at most 4 `publishAppKey`, in that order, every one `key-roots`'s, sent
    by the user (the check already requires every action's sender to be the user);
  - `publishAccount(suite = 2, firstContact)`: 65 bytes of the right form;
  - `publishAppKey(app, kind, label, key)`: `app` IS THE PAGE'S APP; kind 1 with 33 bytes or 2 with 65; the
    label's form;
  - AND THE KEY IS THE VAULT'S OWN ANSWER. A new store on `ConsentStores`, `ownKey(user, ref)`, asks the vault
    (`ks/account-keys`, `ks/app-pub`, `ks/app-xpub`) and each of the three checks compares the bytes in the
    action with it. No check takes the key on the adding frame's word. It costs one vault round a check, only
    for a transaction with a suffix: the first of an account, and the first of an app.
  - not with `confirm`; not from the network's terminal page (its rule stays "the named app's own actions and
    the fuel prefix, nothing else"); from the dock as from the app's own page (the app is the channel's).
  - `rest` holds no action of `key-roots` (the branches already refuse it: denied).
- `DENIED` is unchanged. The suffix is not "an action of key-roots allowed"; it is a shape, as fuel is.

### What happens to the person's transaction

- BEFORE APPENDING the host reads the rows (one pql query) and asks the vault. Row there with this key: nothing
  is appended, remembered `same`. Another key: nothing, `other-passkey`. The read or the vault does not answer:
  nothing is appended and it stays pending. A locked vault is no new failure: the vault that must answer is the
  vault that must sign the transaction.
- THE RACE that is left (another device publishes between the read and the block) cannot fail the transaction:
  the service's action does nothing then.
- WHAT CAN STILL FAIL BECAUSE OF THE SUFFIX: the fuel. The broker decided the fuel prefix before the host
  appended, and a transaction at the very edge of the person's fuel could be refused for the added action. So:
  a suffix that was in a transaction that FAILED, for whatever reason, is not appended again by this host (until
  the page is loaded again). One publication can cost a person one failed transaction a page load, at worst, and
  their retry goes without it.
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
- WHO PAYS: the person. The fuel of one to five small actions in a transaction they were sending anyway, and
  the storage of the rows (about 100 bytes each; at most 1 + 64 an account).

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

- BUILT (with Supervisor's step): the person's own press in Home's account panel, "Publish my keys now", which
  sends the pending `Account` row and the pending rows of apps this device knows, in one transaction, as
  `publish-roots.ts` does today (hash mode, the vault signs). It is user-initiated; it needs no pre-approval.
- NOT BUILT until an app needs it: a plugin's request that cannot wait. Then the supervisor's own question,
  once an account a device, on the supervisor's own surface (never drawn by the page):
  "Let apps publish your public keys right away? Each time, a small transaction is sent from your account by
  itself and uses a little of your fuel. If you say no, your keys are published with the next thing you do in
  that app, and until then people can still write to you." [Allow] [Not now]. The answer is kept in the
  account's settings; `Not now` is asked again no sooner than a month later.

### The terminal

clpsi assembles and signs its own transactions (`rust/clpsi/src/driver.rs`), with no `consent.ts`. The same rule
belongs there (the suffix, the read before, pending kept in the session) and is built with the terminal's step,
not with milestone 3.

## 6B. The account's init keys: handed over at creation

THE OWNER'S RULING (2026-12-13, to the coordinator, on question 10): "Yes.. and invite acceptance too.. you give
it the init keys you need on your account."

ONE NOTION: the account's INIT KEYS are the public keys a new account hands over when it is made. Today: owner
and active (to `auth-sig`). Now also the first-contact extended public key (to `key-roots`). The record that
carries what is `key-roots`'s:

```
InitKeys { suite: u8 = 2, first_contact: [65] }
```

(If the owner chooses an account statement key for signing, section 9, it is one more member of this record and
of the `Account` row. It is not there now.) A new account is then reachable from its first block and never needs
a publication of its own for the `Account` row.

### The vault derives them before the account exists

Confirmed on the branch. `Vault/ui/src/passkey/page.ts` makes the passkey (548), unlocks with its PRF (563), and
derives owner and active from that and the NAME, which was chosen first (on the sign-up service's pages, or the
invite's page) and is in the page's address; it tells them at 617, `ask({ name, owner, active })`, before
anything exists on the chain. M and the first-contact key need exactly the same three things (section 2: the
passkey's secret, the chain's id, the account's number), so the page derives `InitKeys` there and adds it to that
one call: `ask({ name, owner, active, init })`. Both paths start from that line.

### Path 1: the sign-up service

`page.ts` -> `signup.ts` `finalise` (POST `x-signup.<root>/finalise`, `{ ticket, name, owner, active }`) ->
`packages/local/XSignup/src/XSignup.cpp` `finaliseTicket` -> `creationActions(sponsor, name, owner, active,
funded)` (1170), a transaction SENT BY THE NETWORK'S SPONSOR ACCOUNT: `auth-sig::newAccount(name, owner,
active)` (which calls `accounts::newAccount(name, auth-sig, RequireNew)` and records the sender as the account's
recovery partner), then `genesis::welcome(name)` where the network funds new accounts. (`serveCreate`, 1200, the
service's other entry, builds the same actions.)

THE CHANGE: `FinaliseRequest` and `CreateRequest` gain `init`; `creationActions` adds, after `newAccount`,
`Action{ sender = sponsor, service = key-roots, method = initAccount, (name, init) }`. Omitted where the network
has no `key-roots`.

### Path 2: an invite

`page.ts` (`via`: the invite's page asked) -> `Invite/ui/src/accept.ts` `create` (303) -> the invite query
service's `creation(account, owner, ownerSeq, active, activeSeq)` (query-service/src/lib.rs:455), which answers
the packed action -> ONE action, `invite::newAccount(newAccount, owner, active)`, sent by the credential sender
and signed with the invite's key -> `Invite.cpp` `Invite::newAccount` (397): counts the invite, then
`auth-sig::newAccount` (the invite service is the sender, so it is the recovery partner), the inviter, the gift.

THE CHANGE: `creation(...)` and `invite::newAccount` gain `init: InitKeys`; `Invite::newAccount` calls
`key-roots::initAccount(newAccount, init)` right after `auth-sig::newAccount`. `invite::createAccount(name, key)`
(one key, no passkey behind it) is left as it is: such an account is the remainder.

### Why key-roots accepts the write, exactly

`initAccount(account, init)` writes the `Account` row (version 1) only when ALL of:

1. THE ACCOUNT WAS CREATED EARLIER IN THIS SAME TRANSACTION. `accounts` says so: a new read-only action,
   `createdNow(name) -> bool`, answered from a list in the service's memory of the names its `newAccount` made
   in this transaction. (It keeps such a list already for `preapproveAcc`: `PREAPPROVED` in
   `Accounts/service-rs/src/lib.rs`, `preapprovedAccounts` in `Accounts.cpp`, "for as long as this instance
   lives (a transaction)".) THIS IS A CHANGE TO A SYSTEM SERVICE, in both its implementations, and the node's
   promise that a service's memory lasts the transaction and no longer must be confirmed before it is built on.
2. THE CALLER IS WHO CREATED IT: `get_sender()` is the account's recovery partner in `auth-sig` (the sender of
   its `newAccount`: the sponsor, or `invite`).
3. THERE IS NO `Account` ROW for it.

Otherwise it ABORTS, and with it the creation: here that is right (nothing of a person's is taken down; the
creator sent something wrong). Because of 1, NO EXISTING ACCOUNT can ever be given keys by this action: not by
its partner, not by the sponsor, not when it has no row. Because of 2, another action smuggled into the creating
transaction by somebody else cannot do it either. The key is checked as every key is (a point of the curve).

WHAT THE CREATOR IS TRUSTED WITH: it could hand over another first-contact key than the vault told it. It can
already do that with the ACTIVE key, which is worse. And it is found: the account's first host reads the row and
compares it with its vault's answer (section 6A, "the row holds another key"), and says so.

If item 1 cannot be had from `accounts`, the fallback is that only rule 2 and 3 hold, which lets a recovery
partner set the key of an EXISTING account that has no row. That is not acceptable and is not proposed: without
item 1 this is not built, and new accounts use the remainder path.

### Accounts made any other way

No row at creation; the `Account` row is pending and rides the account's first transaction (section 6A).
`keysOf` answers `no-account` until then.

### Tests

- Chain: `initAccount` in the creating transaction by the creator writes the row; refused: for an account made
  in an earlier transaction (by its partner, with no row); by a sender that is not the creator, in the creating
  transaction; a second time; a key that is no point (and the account is then not created).
  `accounts::createdNow`: true after `newAccount` in the transaction, false in the next one.
- XSignup: the finalise transaction has the action after `newAccount`; the row is there in the block the account
  is; a request without `init` is refused; a network without `key-roots` creates as before.
- Invite: `newAccount` with `init` writes the row; a bad `init` creates nothing and the invite is not counted.
- Vault: the `init` the page tells equals what `ks/account-keys` answers for the account after sign-in.
- Host: an account whose row was written at creation has nothing pending at its first sign-in.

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

ADDED: M, the extension, plain and labelled extended keys; `Account`, `AppKey`, `Count`, `publishAccount`, `publishAppKey`, `removeAppKey`; the pinned publication suffix;
`app_pub`, `app_xpub`, the `key` of `app_decap`; the label bound.

TO BE REMOVED, in two separate last steps: (i) the `enc` root and the per-app encryption key as its public child,
once KeyNotes is on the new keys; (ii) the `sig` root and whatever signing is ruled out, after the ruling. Until
then both stand beside the new keys INSIDE THIS BRANCH ONLY. No compatibility path is to reach head.

## 9. SIGNING: laid out for the owner, not decided; nothing of it is built

What `app_sign` is today: ECDSA under the account's per-app child of the `sig` root, over
`SHA-256("psibase/vault/app-sign/v1" || chainId || account || app || u16le(len) || context || digest)`. The vault
builds that WRAPPER; the app is the broker's stamp. EVERY CALLER PASSES A CONTEXT LABEL AND A 32-BYTE DIGEST THE
PLUGIN COMPUTED: the vault never sees what is stated. So "built by the signer" is true of the wrapper only.

### Every caller (branch tips: chat c0b84b68ec, chat-rooms a454981741, mail 7531e77245, hosts 77e14f407c)

Plumbing on claude/land (not callers of their own): `rust/psibase_client_plugin/src/host.rs:306, 396`;
`rust/psibase_broker/src/broker.rs:2037-2068`; `packages/user/Supervisor/ui/src/host/host.ts:941-946`,
`host/app-keys.ts`; `packages/user/Vault/ui/src/keystore.ts` (`ks/app-sign`), `session.ts` (`appSign`);
`rust/clpsi/src/appkeys.rs`, `vaultd.rs:243`; `rust/psibase_vault/src/roots.rs:130`.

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

## 10. What changes for each consumer

- **Vault** (`ui/src`): `app-keys.ts`; `session.ts` (`withMaster`, `withExtension`, `withKey`); `keystore.ts`:
  `ks/account-keys`, `ks/app-pub`, `ks/app-xpub`, `ks/app-decap` with a `key`, `ks/child-public`. The grant is
  untouched.
- **Broker / plugin runtime**: `app_pub`, `app_xpub`, the `key` of `app_decap`; the label bound.
- **Supervisor**: `host/app-keys.ts` (the new calls); publication of the account row; the app row WAITS (1).
- **clpsi / psibase_vault**: M in the terminal vault's memory beside the roots; the hand-off's one payload.
- **KeyRoots**: section 6; `client-plugin/api`: an entry answers the app's key OR the first-contact child, saying
  which.
- **KeyNotes**: opens both kinds; the first-contact walk.
- **Chat, Mail, Files / x-files** (other branches; not touched from here): a pinned key from `keysOf`; the `key`
  argument; where the app row comes from WAITS (1); their store keys WAIT (4); signing WAITS (2).
- **STAYS**: the items and the answer of `app_decap`, the box, the KEM; who names the app; "nobody is asked" for
  an operation; the terminal's memory-only rule; the failure kinds; `app_sign` and the `sig` root until ruled.

## 11. Order of commits (each verified, each builds)

1. This note. 2. `rust/psibase_app_keys` and the vault's `app-keys.ts`, one file of vectors. 3. The vault's
operations. 4. The plugin runtime, the broker, the terminal's vault. 5. `key-roots`: rows, actions, queries.
6. Supervisor. 7. KeyNotes and the walks. 8. The `enc` root removed. 9. LAST AND APART: signing as ruled, and the
`sig` root removed. Whatever WAITS is built after its answer, in its own commit.

## 12. Tests, the write-up, and the owner's questions

- Unit, both languages on one file: every line of section 2; two accounts on one P differ; two apps differ; two
  labels and the two kinds differ; WHAT IT COSTS: a first-contact child plus the published key gives the
  first-contact key AND NOTHING of an app's own key or M.
- Vault operations: another app's stamp opens nothing; first-contact child of X does not open Y's box; `expected`
  for each kind of key; another passkey; locked; not the host; never a private key in an answer; the partitioned
  frame.
- Chain (psitest): only the account writes either row; a publish over the same row, over another key, at the ninth
  label and at the 65th row does nothing and does not abort; bad points abort; remove, and the count; both kinds
  under one label; the queries refuse a request with no session, another host, `X-Psibase-Via`.
- Broker/runtime: only a plugin; the label's form; the 33rd label; items and contexts.
- consent.ts: the suffix with every branch (own, standing, joined, app folder, evidence, fuel before it); refused:
  alone, with `confirm`, from the terminal page, another app's row, a key that is not the vault's answer, a sixth
  action, the wrong order, an action of `key-roots` anywhere else. host.ts: nothing appended when the row is
  there, when the read fails, after a failed transaction; pending after a failure; no second send.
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
5. The terminal: is "the encryption root" M (less than Home), or P (the same as Home)?
6. Is the master for decryption only (the statement key from P beside it)?
7. Generation: raised when, and then everything of section 2's "not specified".
8. May a person remove an app's published key?
9. Two passkeys on one account: accept for now, or bridge first?
10. RULED 2026-12-13: yes, and invite acceptance too (section 6B).

Also for his eyes, outside this change: a terminal keeps the account's ACTIVE key in a file under a passphrase,
as on head. After this change it is the only thing of the account on a terminal's disk, and it is a key at rest
guarded by a password. And one follow-up this makes possible, not proposed here: in a browser that keeps the
vault's storage apart, an app's grant could carry that one app's extension, ending `vault-apart` for its own keys.

## 13. What is built (kept current)

- dd42c50688: the derivation, both languages, `app-keys.json`. (`Extension::secret` / `appSecret` is in the
  library, reached by nothing: question 4.)
- The vault's operations: `ks/account-keys`, `ks/app-pub`, `ks/app-xpub`, `ks/app-decap` with a `key`,
  `ks/child-public` (`Vault/ui/src/session.ts`, `keystore.ts`, `app-keys-ops.test.ts`).
