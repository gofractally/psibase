# ChainMail: design note

Mail between accounts of a psibase network, as close to Gmail as it can be. Every message is sealed by its
sender's device and opened by its readers' devices. This file is the contract between the crates.

NAME. The tree already has a legacy package `packages/user/Chainmail` (account `chainmail`, plain-text mail in
events; Workshop, KvTests, DevDefault use it), and on a case-insensitive disk `ChainMail` is that directory. Until
the owner rules (replace it, or keep both), this app is package `Mail`, account `mail`, shown as "ChainMail".
The account name is ONE constant per crate (`SERVICE`); it is also the app name the keys are derived for.

## Parts

| part | crate / dir | holds |
|---|---|---|
| core | `core/` `mail-core` | every pssz format, sealing over the keys traits, threads, the marks (last-writer-wins), rules, search, attachment blocks, the message schema. No host, chain, clock or randomness. Native tests |
| service `mail` | `service/` | pointers `{recipient, provider, content id, expiry}`, the expiry index, the mailbox bodies; `send`, `take`, `sweep`, `knock` |
| queries `mail+1` | `query-service/` `r-mail` | pql: an account's pointers and a body, ONLY to the signed-in recipient (or sender); the site |
| client plugin | `client-plugin/` + `api/` | the app: store on the device, pinned keys, send and receive, carriers, own-device sync, search, rules. Its API is the UI for page and terminal |
| page | `ui/` | draws; owns only what a browser alone has (data channels, file pickers, dock.peer) |
| terminal | `cli-view/` | list, read, compose, reply, search, labels |

## Keys (never a seed, never an identity file, never a key table of ChainMail's)

An account's two public keys in this app are derived by anybody from its published key roots (`key-roots`):
`Entry::keys("mail", chain) -> AppKeys { version, enc, sig }`; sealing is `AppKeys::seal(context, plain, eph)`,
checking is `AppKeys::verify`. The private side never leaves the vault: `host::app_decap`, `host::app_sign`.
`context` = message type name + schema version (`mail/1`, `knock/1`, `hello/1`, `store/1`).

Core sees only two traits (`core/src/keys.rs`): `PeerKeys { version, seal, verify }`, `Boxes { split, open }`.
The plugin's `src/keys.rs` is the one module that knows where keys come from: `directory` (key-roots'
`roots_of`, then `Entry::keys`), `decap` and `sign` (the host's `app_decap` / `app_sign`, each naming the key
it expects, so that a device with another passkey answers `other-passkey`), and `store_key`. The plugin, the
service and the page are built with nothing else. (`mail_core::keys::double`, feature `double`, is for
mail-core's own unit tests only: hashes of the account's name, no secrecy. The plugin's tests play the vault
with the real derivation, `psibase_app_keys`.)

No roots: `NoKeys` is a typed state. Nothing is sealed to such an account and no content is sent. The one thing
that goes is a `knock`: clear, signed, no content ("X wants to write to you in ChainMail"), once per account;
the mail waits in the sender's outbox until roots appear (30 days, then it fails).

THE DEVICE STORE'S KEY (PROPOSAL, FLAGGED FOR SECURITY REVIEW; one function, `keys::store_key`, until the
platform's construction for local stores is settled). No random root, nothing kept:

    s   = host::app_decap(expected = my enc key in `mail`, [{ eph: P, context: "store/1" }])
    key = SHA-256("psibase mail/1/store-key" | s)

P is one FIXED point of the curve for everybody: the first x of SHA-256("psibase mail/1/store-point" | n),
n = 0, 1, ..., that is on the curve (nobody knows its discrete log). So `s` is a static Diffie-Hellman value
between the account's key in this app and P: the same on every device that has the passkey; bound by the vault
to (network, account, app); not obtainable by another app's plugin (the host knows which app asks); and not
obtainable by sending the account an envelope, because the context is bound into the secret and no message
has the context `store/1`. What to review: that `app_decap` with a caller-chosen one-time key is meant to be
used as a deterministic key derivation at all (it makes the vault a PRF oracle for this app's plugin, which it
already is for every box); that the secret is long-lived (a new version of the roots is a new key: the store
is then re-fetched, not re-keyed); and whether the platform would rather give `host::app_secret(context)`.
The same construction with the context `pair/1` would key what two devices of one account say to each other
before a channel is verified (stage 8); it is not used for anything yet.

## Formats (pssz, `mail-core::wire`)

```
Mail        { id[16], sent_ms, expires_s, from, to[], cc[], bcc[], subject, body, in_reply_to?, references[], attachments[] }
Attachment  { name, mime, size, key[32], owner, chunks: [ChunkRef { path, hash[32], len }] }
SealedMail  { suite, from, from_version, slots: [Slot { to, version, boxed }], nonce[12], text, sig }
Knock       { from, from_version, to, at_ms, nonce[16], sig }      Welcome { from, to, nonce, at_ms, sig }
```

- One content key (32 random bytes) per message: `text = AES-256-GCM(key, nonce, pssz(Mail))`, AAD = SHA-256 of
  the packed header (suite, from, from_version, slots). `Slot.boxed = keys(to).seal("mail/1", key, one-time)`:
  a fresh one-time key per slot. The sender has a slot too (its other devices open the same envelope).
- `sig = app_sign("mail/1", SHA-256("psibase mail/1/sealed" | header | nonce | text))`.
- The content id of an envelope is SHA-256 of its packed bytes: what the chain's pointer carries.
- Bcc: each Bcc reader gets an envelope of its own (same `Mail.id`, `bcc` empty, one slot + the sender's), so no
  reader sees another's slot. The sender's own copy lists `bcc`.
- A reader shows nothing before: the signature verifies under the sender's PINNED keys at `from_version`; its slot
  opens; `Mail.from` is the envelope's `from`; the reader is in `to`/`cc` or the envelope has its slot (bcc);
  the id was not seen (a second copy is dropped).
- Addresses: `name` (this network) or `name@network`. Threads: `references` begins with the thread's first id;
  a reply appends its parent (16 at most, the first kept). A thread's key is `references[0]` or the id.

## Where a message is kept, and delivery

1. DIRECT: a data channel through `dock.peer` when both are online: the envelope goes over it, the receiver
   acknowledges, NO transaction and nothing stored anywhere but the two devices.
2. MAILBOX: `mail::send(to[], provider, cid, ttl, body)`. The chain keeps one POINTER per recipient
   `{to, id, from, provider, cid, size, sent, expires}` and the body once, by `cid`, with the count of pointers
   that still name it. `r-mail` answers a body only to the signed-in recipient or sender. `provider` is the
   sender's preferred provider (Profiles), recorded so a reader knows where the body is.
   PLATFORM GAP (said exactly): there is no provider-side store that serves bytes only to an authenticated
   account and bills the sender (Files and x-ipfs serve everything to anyone and charge nothing). Until there
   is, the body is a row of `mail` on chain (the network is the one provider), the sender pays its storage in
   the `send`, and a body is at most 64 KiB. When the provider store exists the body row moves there and
   nothing else changes: the pointer already names provider and content id.
3. EXPIRY (the sender's self-destruct date, `ttl` from the block's time, 1 hour to 365 days, default from the
   sender's settings): pointers are indexed by `(expires, id)`. Every `send` first removes up to 2 expired
   pointers, the globally oldest first, with their bodies when the last pointer goes. `take(ids)` (a reader has
   its copy) and `sweep(n)` remove too. Whoever's transaction removes rows is credited the freed storage (up to
   what that account itself paid for; the rest goes to everyone): so a sender's clean-up lowers the cost of
   its own send. Nothing expired is readable in the meantime (`r-mail` refuses by the block's time).
4. The receiver's "delete N after I read it" is a setting of the receiver's own devices only, never sent; the
   time read is `seen/<id>` in the marks, where the earliest time holds on every device.

Attachments: content-addressed sealed chunks in the SENDER's Files folder for the app
(`@sender/apps/mail/a/<sha-256 of the sealed chunk, hex>`, `ipfs.apps::app_write`, 1 MiB each, one transaction
each), `AES-256-GCM(attachment key, nonce = chunk number, plain)`. The message carries the paths, hashes and the
key. Files is public: only the sealed bytes are. A reader fetches with `app_read_of` and checks the hash.
The sender's device removes the chunks at the self-destruct date (`app_remove`: the sender is the deleter).

## On the device

Everything is downloaded into the plugin's persistent tables, sealed with the store key: `Env` (envelopes by
cid), `Msg` (the opened mail), `Marks` (the state map), `Draft`, `Outbox`, `Pin` (pinned keys), `Blob`
(attachment bytes), `Meta`. Marks are ONE last-writer-wins map (`chat_core::state`):
`seen/<id>` (earliest holds), `unread/<id>`, `star/<id>`, `box/<id>` (archive|trash|spam), `label/<id>/<name>`,
`labeldef/<name>`, `gone/<id>`, `rule/<n>`, `spam-from/<account>`, `ok-from/<account>`. Drafts are records with
their own stamp. Own devices reconcile three spaces over a verified direct channel (`chat_core::recon`):
envelopes, marks, drafts; then push live changes.

Search runs on the device's copy: words of subject, body, names, attachment names; operators `from: to:
subject: has:attachment label: in: is:unread|read|starred before: after: net:`, `-word`, `"a phrase"`.

Settings (signature, self-destruct default, receiver timer, where mail is kept, notifications) are one file,
`apps/mail/settings` in the account's Files, sealed with the app's key (through the plugin).

## Reused from Chat, and what should become a shared crate

Depends on `chat-core` unchanged for: `state` (the map and its merge), `recon` (summaries, have/want), `parts`
(large frames), `store` (row sealing), and the wire types `Entry, Summary, Have, Want, Fetched, StateEntries,
Part, Space`. Proposed shared crate later (`app-sync` or in `psibase_client_plugin`): exactly those modules,
plus the channel handshake (hello/proof over DTLS fingerprints, written here again over key roots), the sealed
table helper of the plugin's store, and the page's data-channel driver and people field.

## Cross-chain (`name@network`)

BUILT: the address is parsed (`mail-core::address`: `name`, `name@network`), every screen shows the network part
when there is one, and a send to another network is refused whole, before anything is sealed or sent, with the
typed reason `other-network` ("mail between networks is not built yet"). Nothing else. The rest is the design.

1. WHAT A NETWORK IS CALLED. `@network` is the name THIS chain gives a chain id in Relay's list of connected
   networks (the "Networks" app); the message itself carries the 32-byte chain id, never the name. A name with
   no endorsed channel is the typed `no-channel` ("this network is not connected to that one").
2. THE READER'S KEYS. Key roots are per chain (`Entry::keys(app, &chain_id)` scopes the derived key by the chain
   the account is on). The sender's plugin reads the reader's roots from THEIR chain's `key-roots` through a node
   of that network (the address Relay's page already keeps for it), and checks the answer against a block root
   this chain holds for that channel (Relay keeps them, `BLOCK_ROOT_LIFE`): a root that cannot be proven is
   `no-keys`, never trusted. NEEDED FROM THE PLATFORM: a proven read of another chain's table row (a merkle
   branch to a block root Relay holds) as a host call; today only Relay's own messages are proven.
3. THE POINTER TRAVELS, THE BODY DOES NOT. `mail::send` with a reader on another chain keeps the body here as
   now (the sender pays, here, until the sender's date) and calls `relay::send(toChain, "mail", hash(pointer),
   days)` with a pssz pointer `{to, from@chain, provider, cid, size, sent, expires}`. On the other chain anyone
   carrying the proof calls `mail::accept(pointer, proof)`: `mail` there `listen`s on the endorsed channel, checks
   Relay accepted that body hash, and writes a FOREIGN pointer row for `to` (expiry capped by that chain's own
   maximum). One relayed message per reader chain, however many readers it has there. The carrier's transaction
   there is paid by the carrier (Relay's carrier, as for tokens); a reader chain that wants no such cost can
   refuse foreign pointers from chains it does not `listen` to, which is the default.
4. FETCHING THE BODY. The reader's plugin sees a pointer whose `from` has a chain: it asks a node of the
   sender's network for the body by `cid`. `r-mail` answers a body only to its reader, and the reader has no
   session there: so the request is signed with the reader's ChainMail signing key for the SENDER's chain scope
   (`app_sign`, context `fetch/1`, over `{cid, reader, chain, time}`), which `r-mail` checks against the roots
   it reads by the same proven read as in 2. Until that exists a foreign body can only be served to anyone who
   names the cid, which is sealed and unguessable but is a weaker rule than same-chain mail has: NOT acceptable
   as a silent difference, so it stays unbuilt rather than half built.
5. CHECKS ON OPENING are the same plus the chain: the signature is verified with the sender's key derived for
   the SENDER's chain, and the envelope's `from` chain must be the chain the pointer came over. A thread may
   hold people of several networks; a reply goes to each by their own chain.
6. EXPIRY AND CLEAN-UP. Each chain sweeps its own rows by its own clock; the foreign pointer's expiry is the
   sender's date, so both sides drop it without telling each other. `take` on the reader's chain removes only
   the foreign pointer; the body is the sender chain's and goes at its date (or by the sender's own sweep).
7. DIRECT DELIVERY needs none of this beyond 2: two devices that reach each other through `dock.peer` and can
   each prove the other's roots exchange the envelope with no transaction on either chain.
8. KNOCKS do not cross networks (a contentless message from a chain one never dealt with is exactly the spam a
   channel should not carry): a reader on another network who has no roots is `no-keys`, and the send says so.

What is missing, in one line each, for whoever builds it: a proven cross-chain row read as a host call; a node
address per connected network available to plugins; `mail::accept` and the foreign pointer table; `r-mail`'s
signed fetch; the carrier paying for `accept`.

## Open owner decisions

1. The name: replace legacy `Chainmail` (needs Workshop, KvTests, default package lists, CMake edits) or keep `mail`.
2. Minimum and maximum self-destruct period (built: 1 hour to 365 days, default 30 days).
3. May `take` (a reader's own copy made) remove the pointer before the sender's date? Built: yes, it is the
   reader's row to drop; the body goes with the last pointer.
4. Padding of envelopes to size buckets (not built: sizes are visible to the chain).
5. Knocks as spam: built as Chat's rule (one per account, held 30 days).
