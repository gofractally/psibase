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
| service `mail` | `service/` | pointers `{recipient, host, content id, expiry}`, the expiry index, the mailbox bodies; `send`, `take`, `sweep`, `knock` |
| queries `mail+1` | `query-service/` `r-mail` | pql: an account's pointers and a body, ONLY to the signed-in recipient (or sender); the site |
| client plugin | `client-plugin/` + `api/` | the app: store on the device, pinned keys, send and receive, carriers, own-device sync, search, rules. Its API is the UI for page and terminal |
| page | `ui/` | draws; owns only what a browser alone has (data channels, file pickers, dock.peer) |
| terminal | `cli-view/` | list, read, compose, reply, search, labels |

## Keys (never a seed, never an identity file, never a key table of ChainMail's)

An account's two public keys in this app are derived by anybody from its published key roots (`key-roots`):
`Entry::keys("mail", chain) -> AppKeys { version, enc, sig }`; sealing is `AppKeys::seal(context, plain, eph)`,
checking is `AppKeys::verify`. The private side never leaves the vault: `host::app_decap`, `host::app_sign`.
`context` = message type name + schema version (`mail/1`, `knock/1`, `hello/1`).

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

THE DEVICE STORE'S KEY is the platform's one construction (`psibase_client_plugin::host::app_secret`, the
vault's `ks/app-secret`), behind one function, `keys::store_key`:

    key = host::app_secret(expected = my enc key in `mail`, context = "mail/store/1")      (32 bytes)

HKDF-SHA-256 in the vault over the chain, the account, the app and the context: the same on every device of
the passkey, changed only when the passkey or the roots change (the store is then fetched again, not re-keyed),
answered only to this app's own plugin. No random root, nothing kept, no construction of ChainMail's own: the
earlier proposal (a static `app_decap` against a fixed point) is removed entirely, with no second path; a device
store sealed under it does not open and starts empty (the mail is read from the mailbox again). The context
`mail/own/1` is reserved for what two devices of one account say to each other before a channel is verified;
today the own-device channel is verified by the same signed hello as any other and uses no shared secret.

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

## The text is Markdown; what is sealed is compressed, then padded if the sender hides lengths (schema version 4)

A message's `body` is MARKDOWN: what the editor writes, what is sent, what is kept. The page's editor is a text
box with a toolbar that writes the Markdown (bold, italic, strikethrough, heading, lists, quote, link, code, code
block, rule, table; ⌘/Ctrl B, I, K, E; ⌘⇧X, 7, 8, 9) and a Preview drawn by the reader's own component. A toolbar and
a preview rather than text formatted as it is typed: what is in the box is exactly what is sent, a paste brings no
HTML, the device's keyboard, spelling and dictation work as in any text box, and it is the same on a phone.
READING. THE PARSER IS NOT OURS (owner's ruling: an established CommonMark implementation). On the page:
micromark through `mdast-util-from-markdown` with the GFM extension, named in ONE module of shared-ui
(`packages/shared-ui/lib/markdown/parse.ts`: text in, syntax tree out), and drawn by ONE shared component
(`packages/shared-ui/components/markdown.tsx`: the tree as React elements, never an HTML string). The rules are
the component's: raw HTML in a message is drawn as the characters it is; nothing loads (a picture in the text is a
LINK that says "Picture", never fetched: no tracking pixel; a picture to be seen is an attachment); a link is a
whole `http(s)` address with no user part or it is not a link, opens in a new tab with `noopener noreferrer
nofollow`, and shows its real address beside its words; references are not resolved. Mail's own parser is deleted;
its safety cases are the shared component's tests (`ui/src/lib/markdown.test.tsx`, run from Mail because shared-ui
has no test runner of its own). The libraries are bundled into the built site (Files); the site's `_csp` is
unchanged (`script-src 'self'`). Licences: `packages/shared-ui/lib/markdown/NOTICE.md` (58 packages, all MIT).
For a place with no formatting, `mail-core::markdown` over `pulldown-cmark` (MIT; the one place it is named):
`readable` (the terminal: shape kept, marks gone), `plain` (a list's snippet), `searchable` (the search index).
It is app-independent and should move to a crate of its own (`rust/psibase_markdown`) when a second app wants it.
SETEXT HEADINGS ARE OFF IN MAIL. In CommonMark a line of `---`, `-- ` or `===` directly under text makes that
text a heading, so a signature typed without a blank line would be drawn as one. The shared parse module has an
option (`parseMarkdown(text, { setextHeadings })`, `<Markdown setextHeadings>`; default on, CommonMark, for other
apps) that disables micromark's `setextUnderline` construct; Mail passes `false`. pulldown-cmark has no such
switch, so `mail-core::markdown::without_setext` normalises before parsing (a blank line before an underline that
could only be a rule; `=` and `-- ` lines stay text): the terminal, the snippet and the search index read a
message as the page draws it.

COMPRESSION (`mail-core::pack`): `seal` compresses the packed `Mail` (headers and body together) with Brotli
(level 11 up to 32 KiB, level 9 above; window 256 KiB), then seals; `open` unseals, then decompresses into a buffer bounded by the largest
message (128 KiB) AND by 1024 times the bytes that came (floor 4 KiB): a bomb costs its reader the bound, no
more; a sender never seals what would be refused (kilobytes of one repeated byte are "too large").
One format, no flag: the schema's version says it; envelopes of versions 1 and 2 (scratch chains only) no longer open.
An attachment's chunks are compressed (level 5) before they are sealed UNLESS the file's type is compressed
already (`pack::already_compressed`: images but svg/bmp/tiff, audio but wav/aiff, video, zip/gzip/7z/rar/xz/bz2/
zstd, pdf, epub, office documents, woff; with no type, by the name's ending); the attachment record says which
(`packed`), and a chunk must open to exactly the slice of the file it stands for.
PADDING (`mail-core::pack`: `bucket`, `frame`, `unframe`). Compressing before sealing makes the sealed length
depend on the content, and sealed lengths are public. OWNER'S RULING: "padding should be user configurable for on
chain messages because of the cost of storage". So:
- ONE FRAME, inside the seal, for messages and attachment chunks alike: `u32 LE count | compressed bytes | zeros`.
  The zeros either fill it to the next bucket (a multiple of 256 bytes up to 4 KiB; above that a multiple of 1/16
  of the power of two at or below the length: at most 255 bytes more for a short message, at most 6.25% for a long
  one) or there are none. A reader takes both and refuses everything else (a length that is neither the count's
  nor a bucket's, padding that is not zeros, a count beyond the bytes): a sender cannot signal in the padding.
- THE SENDER'S SETTING, "Hide message length" (`Settings.hide_length`, on as it comes: privacy by default; the
  owner may flip it). It governs what the sender's devices keep ON CHAIN: a message in the mailbox, the chunks of
  a file in Files. On: the ladder. Off: no padding, and whoever reads the chain sees the compressed length of
  each (never the content). Two choices, no third: a coarser ladder saves little of what the ladder costs and
  hides less, and would be a number nobody can judge. No switch in compose: a per-message choice is a second
  thing to explain for a saving of a fraction of a cent.
- DEVICE TO DEVICE IS ALWAYS PADDED, whatever the setting: it costs nothing. A message that went by the channel
  and was not acknowledged goes by the mailbox after ten seconds: with the setting off, the same mail is SEALED
  AGAIN without padding (a new content key, new envelopes) and that is what the chain keeps; the padded envelopes
  stay only in the sender's sealed local store until the message goes. A reader who had the first keeps one
  message (a mail is known by its id, not by its envelope).
- VERSION 4, because a version-3 reader refuses a frame with no padding (it would say "malformed"); a version-4
  reader opens everything a version-3 sender made. Scratch chains only so far: nothing to migrate.
- WHAT IT COSTS (measured on the scratch chain at DevDefault prices, `e2e/sizes.mjs`, one reader, the sender's
  own slot included; units of fuel, 10,000 to the PSI): a short note 2,136 hidden against 1,857 shown (+279); 4 kB
  of text 4,443 against 3,932 (+511); 60 kB of text 28,088 against 27,996 (+92). A byte kept costs about 2 units,
  so the ladder costs between nothing and about 510 units under 4 KiB compressed (where the length falls in its
  256-byte step) and at most 6.25% above. A full chunk of a file is the largest bucket that fits a file of Files
  with the seal's 16 bytes (1,015,808 + 16), so the file's part of a chunk is 1,014,780 bytes and ONLY THE LAST
  chunk of a file is ever padded: at most 1/16 of its own length (at most about 14 PSI at 236.6 PSI per MiB).
- WHAT STILL SHOWS with the setting on: the bucket, the number of chunks of a file, who sent to whom and when.

THE SETTINGS are one file of the app's folder in the account's Files (`settings`: `SettingsFile { at_ms,
settings }`, pssz), sealed with the store key (the vault's secret for this app: every device of the passkey opens
it, nobody else, and a changed file is not believed), and the same record in the device's sealed store. A device
reads the file when it opens the mail and takes the newer of the two. Saving asks the person nothing: where
ChainMail has no room in Files yet (no file was ever attached) the settings hold on the device and the page says
why, in the plugin's words (`settings_note`). One transaction a save. Not yet: a device that is already open
learns of a change made elsewhere only when it is next opened.

## Room in the account's Files (attachments)

Attachments are files of `apps/mail/` in the SENDER's Files, under the quota the person gave ChainMail there.
`attach` seals every chunk in memory first, then looks at the room (`ipfs.apps::app_usage`) BEFORE the first
write: with no grant it asks for one (`app_request`: Files' own question; what is needed rounded up to 8 MiB,
at least 16 MiB); with a grant too small it fails `files-full` saying how much more is needed, and nothing was
written or paid for. Every refusal of Files is said in ChainMail's words (`client-plugin/src/files.rs`), never
as the chain's abort text. The page keeps the message as a draft and offers "Give more space" (the dock opens
Files, where "Apps" has "Change quota"), "Try again" and "Leave the file out"; Settings shows used of given.
MISSING IN FILES: an app cannot ask for MORE. `app_request` with a grant of any size shows nothing, and
`app_set_quota` is for Files' own page. Wanted: `app_request(tier, bytes)` asking again when `used + bytes >
quota` (its sheet saying the use, the quota, and what is asked), or a new `app_request_more(tier, bytes, why)`;
and an address of Files' page that opens at "Apps" with one app's quota form open.

## Where a message is kept, and delivery

1. DIRECT: a data channel through `dock.peer` when both are online: the envelope goes over it, the receiver
   acknowledges, NO transaction and nothing stored anywhere but the two devices.
2. MAILBOX: `mail::send(to[], host, cid, ttl, body)`. The chain keeps one POINTER per recipient
   `{to, id, from, host, cid, size, sent, expires}` and the body once, by `cid`, with the count of pointers
   that still name it. `r-mail` answers a body only to the signed-in recipient or sender. `host` is the
   sender's preferred host (Profiles), recorded so a reader knows where the body is.
   PLATFORM GAP (said exactly): there is no host-side store that serves bytes only to an authenticated
   account and bills the sender (Files and x-ipfs serve everything to anyone and charge nothing). Until there
   is, the body is a row of `mail` on chain (the network is the one host), the sender pays its storage in
   the `send`, and a body is at most 64 KiB. When the host store exists the body row moves there and
   nothing else changes: the pointer already names host and content id.
3. EXPIRY (the sender's self-destruct date, `ttl` from the block's time, 1 hour to 365 days, default from the
   sender's settings): pointers are indexed by `(expires, id)`. Every `send` first removes up to 2 expired
   pointers, the globally oldest first, with their bodies when the last pointer goes. `take(ids)` (a reader has
   its copy) and `sweep(n)` remove too. Whoever's transaction removes rows is credited the freed storage (up to
   what that account itself paid for; the rest goes to everyone): so a sender's clean-up lowers the cost of
   its own send. Nothing expired is readable in the meantime (`r-mail` refuses by the block's time).
4. The receiver's "delete N after I read it" is a setting of the receiver's own devices only, never sent; the
   time read is `seen/<id>` in the marks, where the earliest time holds on every device.

Attachments: content-addressed sealed chunks in the SENDER's Files folder for the app
(`@sender/apps/mail/a/<sha-256 of the sealed chunk, hex>`, `ipfs.apps::app_write`, at most 1 MiB each, one
transaction each), `AES-256-GCM(attachment key, nonce = chunk number, slice compressed unless the type is)`. The message carries the paths, hashes and the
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

Settings (signature, self-destruct default, receiver timer, where mail is kept, notifications, whether lengths
are hidden) are one sealed file of the app's folder in the account's Files: see "THE SETTINGS" above.

THE TWO TIMERS. The sender's (`ttl_s`, an hour to a year, the default from Settings, another for any one message in
compose): the chain's pointer carries the expiry, every send clears up to two expired, and past the date no device
keeps or shows a copy. The receiver's (`read_timer_s`, off as it comes): so long after a message was first read,
this account's devices delete their copy; nobody else is told and no other copy is touched.

NEW MAIL, SAID TO THE PERSON (`ui/src/lib/notify.ts`). The plugin decides WHETHER (`notify`: all, what reaches the
inbox, never: spam and what a rule archived or put in the trash are not "the inbox") and says `arrived`; the page
says it: a line in the page while the page is shown; a notice of the device's (the Notification API) when the
page is not shown AND ChainMail has a tab or window of its own (installed, or opened by its address) AND the
person allowed it by their own press in Settings. Several that arrive together are one notice ("3 new messages,
from …"). INSIDE THE DOCK'S FRAME there is no notice while another app is in front: a browser gives a framed page
of another origin none, and the dock has no way to show one for an app yet (asked of the dock's owner: a notice
and a count on the app's icon, said by the app through `dock`). No push from a server: nothing here runs while
no page of the network is open.

THE TERMINAL VIEW (`cli-view`, the site's `/cli/cli.wasm`) holds no logic: every key is a call to the same plugin
the page uses. Proven live in clpsi on the scratch chain (`e2e/terminal.mjs`, 8 steps): an account signs a
terminal in through the browser (the Vault's cli-login page hands over its signing key and key roots), the
terminal's vault answers the plugin's `app_secret`/decap/sign as the browser's does, and in the view the list
shows mail sent from a browser, Enter reads it (Markdown as plain words), `r` and Ctrl+S answer it, the browser
shows the answer; a star, a search with an operator, the folders. A terminal signed in from a key file has no key
roots and is told so (clpsi's own words). clpsi's list of apps names only what `apps.txt` names: mail is not in
it (an outside-package line, listed for the owner); `clpsi open mail` works without it.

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
   days)` with a pssz pointer `{to, from@chain, host, cid, size, sent, expires}`. On the other chain anyone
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
4. (Decided and built: padding to buckets, see "compressed, then padded".)
5. Knocks as spam: built as Chat's rule (one per account, held 30 days).
6. (Decided and built: one shared Markdown module on micromark; Forum's and Chat's adoption is their builders'.)
7. Files: a way for an app to ask for MORE room (taken by the Files owner as #2528; Mail's stopgap stands).
8. Pictures inside the text: today an image in Markdown is a link, and a picture is an attachment the reader
   presses to fetch. Showing attached pictures inline (from the sealed chunks, nothing else fetched) is not built.
9. THE PRICE OF A FILE. Measured on the scratch chain at DevDefault prices: 236.6 PSI per MiB kept in Files (about
   56% disk, 44% the network price of pushing the bytes in a transaction); a new account has about 10 PSI. An
   attachment of any size is out of a new account's reach until bodies and chunks live at hosts or prices change.
