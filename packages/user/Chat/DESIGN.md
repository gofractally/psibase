# Chat, step 1: working design (the brief the parts are built to)

Signal-like messenger for accounts of a psibase network: people and small groups, text, inline attachments,
1:1 and small mesh calls. End to end encrypted and authenticated by chat keys that each account publishes with a
transaction it signs. This file is the contract between the crates; the README is written from it at the end.

## Parts

| Part | Crate / dir | Holds |
|---|---|---|
| service `chat` | `service/` | key directory, sealed mail with a self-destruct time, live events (push, fallback signalling) |
| queries `chat+1` | `query-service/` | pql: keys, whether a name is an account (`account`, `accountsOf`: Accounts is asked), own inbox, rooms |
| wire | `wire/` (if present) | limits, rows, events shared by chain and client |
| core | `core/` (`chat-core`) | ALL crypto, every pssz format, group log, last-writer-wins state, reconciliation, the engine's pure logic. No host, no chain, no clock, no randomness of its own (the caller passes time and random bytes). Native tests |
| client plugin | `client-plugin/` + `api/` | the app: identity, store (persistent tables, sealed), conversations, transports' logic, chain I/O. Its API is the UI, for the page and the terminal alike |
| web view | `ui/` | draws; owns only what only a browser has: RTCPeerConnection / data channels / media, the introducer socket, the vault's seal/open call, file pickers |
| terminal view | `cli-view/` | lists conversations, shows one, sends text |
| introducer | `packages/local/XIntro` (if buildable) | node-local, no transaction: presence and passing sealed introductions between live sockets |

## Keys

- Suite 1: P-256. ECDH + HKDF-SHA-256 + AES-256-GCM to seal; ECDSA (SHA-256, RFC 6979, low S, 64 bytes r||s) to sign.
  Public keys are compressed SEC1 (33 bytes). (The vault's own suite for app keys is P-256 too, `slip10-p256-v1`,
  so the private halves can move into the vault when it gains an ECDH call.)
- One 32-byte chat seed per account. From it (HKDF-SHA-256, salt = chain id, info as below), the same on every device:
  `enc` secret scalar (`psibase chat/1/enc`), `sign` secret scalar (`psibase chat/1/sign`), store key
  (`psibase chat/1/store`, AES-256-GCM, rows at rest), device-pairing key (`psibase chat/1/own`).
  A scalar is the 32 HKDF bytes with a counter byte in the info, counter raised until the bytes are a valid scalar.
- WHERE THE SEED COMES FROM (stand-in, flagged): the vault has no ECDH/sign-for-an-app call a page or client plugin
  can reach (only `seal`/`unseal` of bytes under the app's passkey-derived settings key). So the seed is 32 random
  bytes made once, kept as the app's settings file `identity` in the account's Files, sealed by the vault (common-lib
  `openSettings`): every device with the passkey opens the same seed. The page opens it and hands it to the plugin
  (`unlock`). The chain's key row is the arbiter if two devices make a seed at once: the one whose `setKeys` lands
  wins, the other reads the file again.
- The chain row (service `chat`, table Keys): `{ account, version, enc_key, sign_key, set_at }`, set by `setKeys`
  in a transaction the account signs. Peers PIN `(version, enc_key, sign_key)` per account on first use; a later
  version is accepted and the conversation shows "safety info changed" until the user acknowledges it.

## Formats (all pssz; defined once in `chat-core::wire`)

```
Sealed   { suite: u8, from: Account, from_version: u32, eph: [33], slots: Vec<Slot>, nonce: [12], text: Vec<u8>, sig: [64] }
Slot     { to: Account, version: u32, wrapped: [48] }        // AES-256-GCM(content key), key = HKDF(ECDH(eph, to.enc), info = "psibase chat/1/slot" | from | to | eph), nonce 0
sig      = ECDSA(sign key of `from`, SHA-256("psibase chat/1/sealed" | pssz(Sealed with sig zeroed)))
text     = AES-256-GCM(content key, nonce, pssz(Message)), AAD = SHA-256(pssz(header fields: suite, from, from_version, eph, slots))
Message  { id: [16], conv: [16], sent_ms: u64, body: Body }
Body     = one of: Text { text, reply_to: Option<[16]>, attachments: Vec<Attachment{ name, mime, bytes }> }
                   React { target: [16], emoji: String, on: bool }
                   Receipt { delivered: Vec<[16]>, read: Vec<[16]> }
                   Group { ops: Vec<SignedOp> }                 // membership log entries
                   Missed { call: [16], video: bool }           // a call that was not answered
                   Intro { .. }                                 // WebRTC introduction (below)
                   Own { .. }                                   // only between devices of one account (state entries)
                   Picture { op: SignedOp, bytes: Vec<u8> ≤ 8192 } // a group's picture: the operation that names it, and its bytes
```

- One ephemeral key per message serves every slot. The sender has a slot of its own (its other devices).
- A receiver shows nothing before: the signature verifies under the PINNED sign key of `from` at `from_version`;
  its own slot opens; `Message.conv` is a conversation that `from` is a member of at the receiver's membership
  state (a 1:1 id is derived, below); `id` was not seen before (replay) — a second copy is dropped silently.
- Conversation id: 1:1 = first 16 bytes of SHA-256("psibase chat/1/dm" | min(a,b) | max(a,b)) (accounts as u64 LE);
  group = 16 random bytes chosen by the creator.
- No double ratchet and no shared long-lived group key: every message is fanned out to each member's long-term key
  with a fresh ephemeral key. (A ratchet conflicts with keys that are the same on every device and derive from
  the passkey.) Consequence, stated in the README: no forward secrecy against a later compromise of an account's
  chat seed; compromise of one message key exposes one message.

### Groups (cap 32 members)

`SignedOp { op: Op, by: Account, by_version: u32, sig: [64] }`, `Op { group: [16], seq: u32, prev: [32], at_ms: u64, what }`,
`what` = Create { name, members } | Add { members } | Remove { members } | Leave | Rename { name } | Picture(PictureRef)`
(pssz index order is the wire format: new alternatives are appended, never reordered).
`prev` = SHA-256(pssz(previous SignedOp)), zero for Create; the signature is over SHA-256("psibase chat/1/op" | pssz(Op)).
Rules: Create is seq 0 and makes `by` the admin and a member (`members` are the OTHERS and may be empty: a group
of its creator alone, which people are added to later); any member may Add (up to the cap), Rename and set or
take away the Picture;
only the admin may Remove others; anyone may Leave (the admin leaving passes admin to the longest-standing member).
An op is applied only if seq = head+1, prev matches, `by` is a member at that point and its signature verifies under
its pinned key. Two ops with the same seq: the one with the smaller SHA-256 stands (the other's author re-issues).
A Group message goes to (members before ∪ members after); an Add sent to the new member carries the whole log.
A message to a group has a slot for each CURRENT member only, so a removed member has no slot in later messages;
a receiver drops a group message from an account that is not a member at its own log head.

### A group's picture

`PictureRef { hash: [32], mime: String ≤ 127, size: u32 }`: SHA-256 of the bytes, one of `image/webp`, `image/jpeg`,
`image/png`, at most 8192 bytes (`wire::MAX_PICTURE_BYTES`); all zero and empty = the picture is taken away.
- WHO: ANY MEMBER, exactly as Rename (`group::transition`: the author must be a member at that point; nothing
  more). A group's name and its picture are the same kind of thing, the log says who changed either, and an admin
  who dislikes one sets another. Not the admin only: the admin's one power is removing people.
- WHERE IT IS RECORDED: in the signed membership log (`What::Picture`), so every member's device folds the same
  picture (`Group::picture()`: the last Picture of the log unless that one took it away), a line says who changed
  it, and two members changing it at once converge by the fork rule like any two operations.
- HOW THE BYTES TRAVEL: sealed to the members like any message, never on chain in the clear: `Body::Picture
  { op, bytes }`, the operation and its bytes in ONE message. Sized for the mailbox: 8192 bytes + the operation +
  32 slots (about 2.2 KiB) is under 11 KiB of the 16 (core test). A receiver applies `op` as any operation
  (`Group::apply`) and keeps `bytes` ONLY IF that operation is in its log and `SHA-256(bytes)` and their length are
  what it names (`engine::take_picture`); anything else is dropped and the group shows its generated picture until
  the right bytes come. From an account that is not a member the whole message is refused (`receive`: NotMember),
  or held if the group is not known yet (it then waits for the log).
- A MEMBER ADDED LATER is sent the log (as before) and then, in the same transaction, a `Body::Picture` with the
  operation that set the current picture and its bytes (that operation is one it already has from the log: a
  duplicate; the bytes are checked against it as above). A message of its own, so that neither a long log nor the
  picture pushes the other over the mailbox's limit. If the adder's device never had the bytes, none are sent.
- WHY NOT A FIELD OF `GroupOps`: a pssz record's offsets are as wide as its largest possible encoding needs.
  `GroupOps` (128 operations) is under 64 KiB and has 16-bit offsets; 8 KiB more takes it over and every
  `GroupOps` would pack differently (measured: an older one no longer unpacked). A new alternative appended to
  `Body` and to `What` changes no byte of anything that existed.
- THE PAGE makes the picture small before it gives it to the plugin (`ui/src/lib/group-picture.ts`, the constants
  in one place): centre-cropped to a square of 128 px on a canvas, WebP (JPEG where the browser has no WebP
  encoder), re-encoded at falling quality, then at 96 and 64 px, until it is at most 8192 bytes.
- A STORE WRITTEN BEFORE THIS: nothing of it is read differently. `Ops` rows (`SignedOp`) and `Env`/`Held`
  envelopes hold only alternatives whose index did not move; `ConvRow`, `Msg`, `OutRow` did not change; the
  pictures are a NEW table (`Pic`), empty on such a device. A group made before simply has no picture.
- Until one is set (and wherever the bytes are not on the device): the generated one.

## Transport (an interface; three carriers of the same `Sealed` bytes)

1. **Direct**: an RTCDataChannel between two devices (of two accounts, or of one account). Free.
   Handshake on a new channel, before anything else is accepted: each side sends
   `Hello { account, version, device: [16], nonce: [32], fp_local: [32], fp_remote: [32] }` signed with its sign key over
   SHA-256("psibase chat/1/hello" | pssz(Hello)); the page reads the two DTLS fingerprints (SHA-256) out of the SDP
   actually applied. A side accepts when the signature verifies under the peer's pinned chain key, the peer's
   `fp_local` equals its own `fp_remote` and vice versa, and then answers `Proof { sig over SHA-256("…/proof" | both nonces | both devices) }`.
   After that the channel is "verified": frames are pssz `Frame`s — `Mail(Sealed)` (stored and shown like any mail),
   and unsigned small ones that the verified channel itself authenticates: `Typing { conv, on }`, `Ack { ids }`
   (delivered), `Call(..)` signalling, `Have/Want/…` (own devices only: reconciliation). Frames are at most 16 KiB;
   a larger `Sealed` is sent as `Part { id, index, count, bytes }`.
2. **Mailbox** (offline, or direct failed): `chat::send(to, ttl, body = Sealed)`; self-destructs after 30 days by
   default; the receiver's device fetches (`inbox` query, or the Mail live event), verifies, stores, and
   acknowledges with `chat::ack(ids)`, which deletes its row. Body cap 16 KiB.
3. A provider mailbox later replaces 2: nothing above the `Carrier` trait knows which is used.

Sending policy per recipient account: a verified direct channel to at least one of its devices → direct, and the
message is marked delivered on that device's `Ack`; else mailbox. A message is never sent both ways to one
account, except that a direct send with no `Ack` within 10 s is re-sent by mailbox (the receiver drops the duplicate id).
Own other devices: direct when connected (reconciliation makes them equal); not mailed.

AS BUILT (stage C; `client-plugin/src/direct.rs`, `own.rs`; the page's `ui/src/rtc/live.ts`). Every frame is an
envelope of the published message schema (MESSAGE-SCHEMA.md): `hello`, `proof`, then `mail`, `part`, `ack`,
`typing`, `state`, and the two calls of reconciliation (`sync: summary -> have`, `fetch: want -> fetched`, paired
with `Pairing`). What stage C decided:
- A message goes direct only when EVERY recipient account has a verified channel to this device; a group with one
  member away goes by the mailbox, whole. `ConvInfo.direct` says which, and the conversation's head says "Direct".
- Each account's `ack` takes it out of the message's recipients; no `ack` in 10 s (`ACK_MS`), or the channel
  closing, sends the SAME envelope to the rest by the mailbox (or leaves it `waiting` if it is too large for it).
- Mail that came over a channel owes no delivered receipt (the `ack` is it). A read receipt is a sealed mail
  like any other and goes over the channel when there is one: delivered and read cost no transaction.
- A channel is made only with an account the user KNOWS (a conversation that is not a request, or the user's own
  account). An introduction from anybody else is dropped, and the sender learns nothing.
- A hello is said: to the user's own account when the page starts (and again after a connection to an own device
  ended); to an account whose conversation is opened, that a message is being sent to, or that the dock says is
  here (`presence`), at most once in 30 s. A hello said to everybody means "this page just started": the device
  that hears it drops whatever connection it had to that device, at any stage, and begins again.
- The plugin outlives a page. The page says `intro_state(up)` at every start, and the plugin forgets the
  connections of the page before.
- Nothing is sent to say goodbye (`Bye` is read, never sent): the other side learns from the channel closing,
  from the connection's state, or from the 10 s without an `ack`.

Attachment caps (step 1): a whole `Sealed` is at most 256 KiB over a direct channel and 16 KiB in the mailbox.
A message too large for the mailbox waits in the outbox ("waiting for <name> to come online") until a direct
channel exists. Larger files are deferred to a later step (Files).

### Introductions (how two devices get a data channel)

`Intro { from_device: [16], to_device: Option<[16]>, cid: [8], what }`, `what` = Hello (presence: "this device is open")
| Offer { sdp } | Answer { sdp } | Bye. Non-trickle: the page waits for ICE gathering (cap 2 s) and sends the whole
SDP. An Intro travels as a `Sealed` (signed, sealed to the other account, or to oneself for own devices), over an
**Introducer** — an interface `{ present(), send(to accounts, bytes), on_message }` with two adapters:
(a) PRIMARY: the node-local introducer of the callee's preferred provider (named in its public Profile): sockets,
no transaction, nothing stored; (b) FALLBACK: `chat::signal(to, data)` — a transaction that emits a live event
readable only by the named accounts (data ≤ 1900 bytes; an Intro larger than that is sent in parts).
The device with the lower device id makes the offer; a stale or replayed offer cannot complete the Hello/Proof.

AS BUILT: an introduction is the schema's sealed `intro` and travels as every other blob of Chat's does, by the
plugin's `peer_send` event and `peer_in` method (the page's `peer.ts` and `dock.peer`); there is no second pair
of calls for it. A hello to an account goes to every instance of it; the offer and the answer go to the ONE
instance the hello came from. With the fallback (the page said `intro_state(false)`: it is not in the dock) a
hello is sent ONLY together with a message (the `signal` action rides in the message's transaction): nothing is
spent to find out whether somebody is there, and the user's own devices are not looked for.

A LARGE DESCRIPTION (stage C fixes). A sealed `intro` of more than 4096 bytes (what `dock.peer` passes in one
blob; `wire::MAX_PEER`) is NOT dropped and nothing is cut out of it: it goes through the introducer as the
schema's `part`s, each at most `PEER_PART_BYTES` (3900) of the envelope, exactly as it goes over the chain's
signal, and the other side puts it together (`direct::peer_part`: pieces only from the own account and known
accounts, at most 32 senders' at once, the whole only if it is an `intro` of at most a frame). This was chosen
over trimming because it loses nothing, needs no new type and no rule about which candidates matter. The
plugin takes a description of at most `MAX_SDP` (12,000) bytes, which is four parts; only ABOVE that does the
page leave candidates out (`rtc/live.ts` `fitted`): one at a time, the last of the kind (host, srflx, prflx,
relay) there are most of, until it fits, so every kind that was gathered stays. Limit: between two accounts
that are not each other's Contacts the dock lets three blobs an hour through from a sender it has not
answered, so an offer in several parts to such an account can fall short; then no channel is made and the
mailbox carries, as when nobody is there.

### ICE servers

The servers a connection may try are `dock.peer.iceServers()` and nothing else: the page has no list of its own
and asks no node and no host. It asks the dock AS EACH CONNECTION IS MADE (`rtc/live.ts`, `start`), not before and
not by a clock, and keeps nothing: a relay's credential ends within the hour, and the dock hands out the one it
holds. The answer is `{ stun: string[], turn: [{ urls, username, credential, expires }], why? }`: what the relay of
the person's OWN host gave (each person uses their own host's relay and is counted there for their own end of a
connection; `packages/local/XFiles/RELAY.md`), joined by the dock with what the person configured themselves.
Empty lists = host candidates only, and a direct connection is tried; `why` then says why the host gave none: the
account lists no host or its host runs no relay, or the host could not be asked, refused, or answered what could
not be read (common-lib `dock.ts`, `IceWhy`). Chat shows nothing of `why`. The UI says "direct" or "relayed" from
getStats.

AS BUILT (gofractally/psibase#3024): the dock's side is Home `ui/src/host-relay.ts`. THE DOCK HAS NO WAY TO A HOST
YET (its own client plugin has no call that asks a host's `GET /v1/ice`), and there is no setting for a person's
own servers, so the lists are empty for everybody: `why` is `no-host` for an account that lists no host and
`unreachable` for one that does. `Rtc.route(account)` is "direct" or "relayed" from the candidate pair in use; the
head of a conversation says "Relayed" in place of "Direct" where a server carries a member's channel.

## Calls

Media rides the SAME verified RTCPeerConnection as the data channel (tracks added, renegotiated over the channel:
`Call::Offer/Answer { call: [16], video, sdp }`, `Ring`, `Accept`, `Decline`, `Hangup`, `Busy`). Each side also
sends `CallBind { call, fp_local, fp_remote, sig }` signed by its chat sign key over the DTLS fingerprints of the SDP
in use; the UI shows "verified" only when the peer's CallBind verifies and matches. No channel to the callee →
introduce first; the callee offline or no answer in 30 s → `Missed` is stored in the conversation on both sides
(mailbox for the callee). Group call: a mesh of the pairwise connections, at most 4 participants.

## Local store and own-device state

Plugin persistent tables (kept by the host on the device; IndexedDB in a browser), every value sealed with the
store key (AES-256-GCM, AAD = table | key). Messages are kept in chunks per conversation. Read marks, drafts,
deleted-for-me, accepted requests, pins: one last-writer-wins map `key -> { value, stamp: (lamport, device), deleted }`
(merge commutative, associative, idempotent). Two devices of one account that have a verified channel reconcile
message ids and state entries and then push live changes.

AS BUILT (stage C). WHEN A MESSAGE WAS READ is state: `seen/<conv>/<message>` = the time, 8 bytes, and THE
EARLIEST TIME HOLDS whichever device wrote it and in whatever order they merge (`chat-core::state`; it replaces
the per-conversation `read/` mark). `mark_read` writes one for each message newly seen and sends a read receipt
only for those; `seen_at(conv, id)` reads it. Unread counts are counted again from these entries.
Reconciliation is a pull, the same both ways: at a verified channel to an own device each side asks, space by
space, "this is what I hold" (`sync`); the other answers with its ids where they differ and with nothing where
they do not; what is lacking is asked for (`fetch`) and comes as the ORIGINAL sealed envelopes (`mail`, in parts
where large) or as `state` frames. The spaces: the conversations (2), the groups' logs and pictures (3), and
per conversation its state (1) and its messages (0). After that each device sends the other, as it happens,
every envelope it sends or receives and every state entry it writes.
WHAT CONVERGES: conversations (groups with their logs and pictures), messages of both directions with their
attachments, when each was read, drafts, accepted requests (and that a conversation the user opened is none),
declined (blocked) ones, deleted-for-me, acknowledged safety changes, and since the stage C fixes THE TICKS
UNDER ONE'S OWN MESSAGES, THE REACTIONS and THE ORDER OF THE LINES.

TICKS AND REACTIONS ARE STATE (stage C fixes), not kept envelopes. Why state: the Delivered tick of a message
that went over a channel is the channel's `ack`, which is no envelope at all, so "keep the signed envelope and
reconcile it" could not have carried it; a reaction is put and taken back, which needs "what was said last
holds", and that is what the state map is; and the map is the ONE path two devices already reconcile by (its
space, its `state` frames, its live push), so nothing new travels. The entries (`chat-core::state`):
`got/<conv>/<message>/<account>` and `readby/...`: when that account first had, first read, a message of the
user's: a time, THE EARLIEST HOLDS. `react/<conv>/<message>/<account>/<emoji>` = pssz `wire::Reacted { at_ms,
on }`: put or taken back and when its author said so, THE LATEST `at_ms` HOLDS (a device's own next saying is
always later than what it holds). A receipt or a reaction that arrives writes the entry and the line; an entry
merged from another device does the same to the line; a line that arrives after its entries is dressed from
them (`engine::tick`, `react`, `dress`). Receipts and reactions are therefore no longer handed to the other
device as envelopes. Reactions under a line are listed by emoji and then by account name, so the list is the
same everywhere (before: in the order they came to that device).

THE ORDER OF A THREAD (stage C fixes; `chat-core::order`, the one definition). A line's place is `(at, said,
id)` ascending. `said` is the time its sender said (`sent_ms`; a group operation's `at_ms`); `at` is `said`,
EXCEPT that nobody's clock puts a line in the future: where a line says a later time than the moment this
account first received it (or made it), that moment is `at`, written once as state (`at/<conv>/<message>`, the
earliest holds), so every device of the account has the same. A message that arrives late (the mailbox after
direct ones, another device of the account) is therefore PUT IN where it was sent, not appended
(`engine::append` finds the place from the end, one look for a line that is newest; `put_again` moves a line
whose `at` another device knew earlier). A sender says now, at least 1 ms more than its previous message, and
at least 1 ms more than every one of the newest lines it has SAYS: an answer stands after what it answers on
the other side too, whose clock may be the one ahead. The time shown beside a line is `at`.
Not done by this: a message from a clock that is BEHIND is taken at its word and stands among older lines;
two ACCOUNTS need not see one order (each clamps to its own arrivals); conversations kept before this fix
keep the order they had (nothing is sorted again); the state of a conversation is reconciled for its newest
4096 entries, beyond which an old line's `at`, ticks and reactions are what each device has.

WHAT STILL DOES NOT CONVERGE: whether an own message is still `sending`, `waiting` or `failed` (the outbox is
a device's own; once it is delivered or read the tick is state); the lines that say a key changed (each
device notices for itself; that it was acknowledged converges); a conversation the user opened BEFORE this fix
and never accepted can still show as a request on a second device until it is opened there. On the chain's
fallback there is no own-device connection at all.

## Who is who

Names and avatars come from Profiles; "who do I know" from Contacts. A first message from an account that is
neither a contact nor already accepted lands in Requests: sender name and text only, attachments not shown or
decoded, until accepted (a last-writer-wins entry, so every device agrees).

## The client plugin's API (what both views use; JSON at the page, bytes as hex)

The plugin is the brain; a view owns only what its host alone has. All lists are connections (`Page` in). This
section is the interface as built (`client-plugin/api/src/lib.rs`, crate `chat-client-api`; interface `chat`,
events `chat.events`). Only the app's own view is answered (but `card`, for the landing page). An id (`conv`,
a message's `id`, `device`) is 16 bytes as 32 lowercase hex digits. Before `unlock` every method but `status`,
`make_seed_needed`, `unlock`, `settings_read` and `settings_write` fails with "locked: ...".

A SECOND SIGN-IN TO A LIVE INSTANCE (issue 2828): the plugin's own guard. NO HOST DOES THIS TODAY: an instance has
one user for its whole life (one user per broker and per browser host; `login` is an instance's first message and
is sent once), so another account on the device has another instance, whose memory is empty. The plugin does not
lean on that. A seed is the account's that opened it. Should a host sign ANOTHER account into a live instance (the
two told apart by their numbers, never by their texts), the plugin drops the seed there and then, in `login`: the
keys and all that was opened under them leave its memory, and nothing is sent or taken in under them. Without the
guard every call would answer and act with the open seed whoever was signed in.
Until that account opens a seed of its own, every method that answers or changes an account's chat data
fails it with exactly "locked"; `status` and `card` are those of a device whose seed is not open; `knocks` are
the knocks at the account signed in (a knock is kept with the account it came for, also through the drop);
`peer_in` notes a knock and takes nothing else. The first account, signed in again, opens its seed as at a first
use. An `unlock` that another account's sign-in overtook (it signed in while the store was read) opens nothing
and fails with "locked".

Identity
- `status() -> { user, unlocked, published, mismatch, key_version, device, introducer: "provider"|"chain"|"none", pending }`.
  `published`: the chain's key row holds exactly this seed's keys. `mismatch`: the chain has a row with OTHER keys
  (another seed was published); nothing is published over it except by `publish_keys`, and nothing is sent while
  it lasts. `key_version`: the chain row's version (0: none). `introducer` is `"none"` today. `pending`: how many
  pieces of work wait for a transaction (see `sync`).
- `make_seed_needed() -> bool`: the account has no key row (a view that finds no seed file then makes a seed).
- `unlock(seed) -> status`: the 32-byte seed the view opened with the vault; kept in memory only. Derives the
  keys, opens this device's store, reads the chain's key row, reads the whole inbox (pages of 50) and subscribes.
  It publishes nothing.
- `publish_keys() -> status`: one transaction (`setKeys`) if the chain row is absent or differs; with `mismatch`
  it is the user's "use this device's key" and the version rises. Nothing if the row is this seed's already.
- `settings_read() -> bytes | null`, `settings_write(bytes)`: the seed's file (`apps/chat/identity` in the
  account's files, the vault's sealed bytes, at most 4096), through the Files plugin (`ipfs`: `app_read`,
  `app_write`). Files asks the user once whether Chat may keep files for the account.
- `sync() -> n`: does the work that waits for a transaction, in one; `n` transactions were made (0: nothing to
  do). A view calls it when it hears `sync_wanted`. See "Transactions" below for why a view must.
Conversations and messages
- `conversations(page) -> Connection<ConvLine { conv, group, peer, title, last_text, last_at_ms, last_from, unread, request, safety_changed, online, waiting, picture }>` (newest first; cursor = `conv`). `online` is false today. `peer` is the user's own account for the conversation with oneself, whose `title` is "Notes to self". `waiting`: a message of the user's is `waiting` there. `picture`: a group's picture, where it has one AND its bytes are on this device: their SHA-256 as 64 hex digits (a view keeps the bytes by it); null: the view draws the generated one; always null for a request.
- `conversation(conv) -> ConvInfo { conv, group, title, admin, members: [{ account, name, nickname, avatar, online }], request, safety_changed, draft, left, picture }`. `left`: a group the user is no longer in (nothing can be sent). `nickname` is always empty (see "Who is known").
- `messages(conv, page) -> Connection<MessageLine { id, from, mine, sent_ms, kind: "text"|"missed"|"group"|"safety", text, reply_to, reply_preview, reactions: [{ emoji, by: [account] }], attachments: [{ index, name, mime, size }], state: "sending"|"waiting"|"sent"|"delivered"|"read"|"failed", note }>` (oldest first: `last: n` is the newest page, `before` its start cursor the page above).
  A `group` line: `note` is `created|added|removed|left|renamed|picture`, `from` did it, `text` is the name (created, renamed), the accounts, separated by spaces (added, removed), or the new picture's hash (picture; empty: it was taken away). A `safety` line: `from`'s key changed. A `waiting` or `failed` line: `note` says why. In a group, `delivered`/`read` mean EVERY other member. Where there is no other (a group of the user alone) a line is `sent` and stays so; a note to oneself is `read` at once.
- `attachment(conv, id, index) -> bytes` (refused for a conversation that is still a request)
- `send_text(conv, text, reply_to, attachments: [{ name, mime, bytes }]) -> id`: stored at once (`sending`); returns when its transaction was applied (`sent`) or refused (`failed`, the host's words in `note`). Sealed larger than 16 KiB: `waiting`, no transaction (it goes when a direct channel exists). TO AN ACCOUNT WITH NO CHAT KEY YET: `waiting`, no transaction; sealed and sent when the key appears, `failed` after 30 days. WHERE NOBODY ELSE IS (a group of the user alone, the conversation with oneself): sealed to the user's own key and kept, NO transaction, `sent` (a note to oneself: `read`). Refused in a request (accept first) and in a group the user left.
- `retry(conv, id)`: tries a `failed` message again (one that waited 30 days for a key is held again).
- `react(conv, target, emoji, on)`; `delete_for_me(conv, id)`; `mark_read(conv)`; `set_draft(conv, text)`
- `open_dm(account) -> conv`: ANY account that exists, with chat keys or without (what is written to one without waits), and the user's own ("Notes to self"); refused for a name that is no account ("there is no account named ..."); opening accepts a request and takes back a decline. `create_group(name, members, picture: { mime, bytes } | null) -> conv`: `members` are the others, NONE to 31 (none: a group of the user alone, no transaction); `picture`: the group's picture from the start, in the same transaction; `add_members(conv, members)` (the added get the whole log and what is written from then on, nothing from before); both refuse a member that has no chat key yet. `remove_members(conv, members)` (the admin only); `rename_group(conv, name)`; `leave_group(conv)`
- `set_group_picture(conv, bytes, mime)`: ANY MEMBER (as `rename_group`); `bytes` 1 to 8192, `mime` one of `image/webp|image/jpeg|image/png` (the view makes it small first); one transaction (none in a group of the user alone); the same picture again is nothing. `remove_group_picture(conv)`: any member; nothing where there is none. `group_picture(conv) -> { hash, mime, bytes }`: the picture `ConvLine.picture` names (the plugin checked the bytes against the signed log); refused for a request and where there is none here.
- `accept_request(conv)`; `decline_request(conv)` (deletes it here; what comes for it later is dropped); `acknowledge_safety(conv)`
- `people(filter) -> [{ account, nickname, name, avatar, state: "ready"|"no-key"|"no-account", me }]`, at most 50: the user's own account first (`me`; where `filter` is empty, part of its name, or the beginning of "notes to self"); the accounts of the user's own (non-request) conversations whose name contains `filter`; the account `filter` stands for in Contacts (`nickname` = `filter` when that is not the account's name; only where Chat is allowed there, see `contacts_lookup` / `people_in_contacts`); and THE ACCOUNT OF EXACTLY THAT NAME, whatever it is. `state` is the chain's word (`accountsOf` of Chat's own query service, no other app asked): `ready` (chat keys), `no-key` (the account exists and never opened Chat: it can be written to, and waits), `no-account` (only for the typed name, and not where Contacts knows it as a nickname).
Carriers (the page reports, the plugin decides). BUILT (stage C).
- to the page (events): `rtc_offer { cid, account, device }` (make an offer), `rtc_answer { cid, account, device, sdp }` (take this offer, make an answer), `rtc_accept { cid, sdp }` (take this answer), `rtc_send { cid, bytes }`, `rtc_close { cid }`; `cid` is 8 bytes as 16 hex digits. Introductions leave by `peer_send { to, instance, bytes }` like every blob for `dock.peer`.
- from the page: `rtc_local(cid, sdp)` (the offer/answer it made, ICE gathered), `rtc_open(cid, fp_local, fp_remote)`, `rtc_frame(cid, bytes)`, `rtc_closed(cid)`, `rtc_failed(cid)`, `intro_state(up)` (at every start of the page), `presence(accounts: [{ account, online }])` (at most 64; also the plugin's turn to say hello again), `typing(conv, on)`. Introductions arrive by `peer_in(from, instance, bytes)`.
- reads: `channels() -> [{ cid, account, device, own, verified, via: "provider"|"chain", intro_out, intro_in, verified_ms }]` (the connections as they are, with the bytes of introductions each took); `seen_at(conv, id) -> ms` (0: not read); `ConvInfo.direct`; `ConvLine.online` / `Member.online` (a verified channel, or the dock said so in the last 90 s); `status().introducer` ("provider", "chain", or "none" before the page said).
Calls (media is the page's; who may ring whom, state and verification are the plugin's). DECLARED, NOT BUILT, as above.
- `call_start(conv, video) -> call`; `call_accept(call)`; `call_decline(call)`; `call_hangup(call)`; `call_sdp(call, cid, kind, sdp, fp_local, fp_remote)`
- events: `call { call, conv, from, video, state: "ringing-out"|"ringing-in"|"connecting"|"active"|"ended", reason, verified, peers: [{ account, cid, verified }] }`, `call_sdp { call, cid, kind, sdp }`
The app's icon (for Home; this page calls neither). BUILT.
- `badge() -> { count, notices: [{ id, title, text, path, at }] }`: the form every app says its badge in (`psibase_client_plugin::badge`; here `client-plugin/src/badge.rs`). `count`: the conversations that hold something the person has not viewed, each ONE however many messages it holds; a request is one until it is accepted or declined. A notice for each of the newest eight of them, about its newest unread message: `title` as the list names the conversation, `text` the message's first line ("Picture", "Attachment" or "Missed call" where it has no words; of a request "Message request", never its words), `path` `/c/<conv>`, `id` and `at` from the time the message says and its id, never a device's clock. Before `unlock`, and while the account signed in is not the one whose seed is open: 0 and no notices (it does not fail with "locked").
- event `badge_changed { badge }`: the whole value, said only when it is another than the account was last told.
Live queries (the read side as queries). BUILT: `status`, the two lists, one conversation and its lines, `knocks`.
- `live(query)`: `query` is a request prepared against the plugin's published schema (`client-plugin/api/schema.bin`; the same with every description as text, `api/schema.graphql`). It is answered with items `{ block, pending, followed, answer }`: one at once, and one more whenever the answer is another (`client-plugin/src/live.rs`: when; `src/query.rs`: from what). The module is of contract 2. A query asks nobody and does nothing. Only the app's own view opens one.
- `status`: what `status()` answers. `conversations(first, after)`: the conversations the person accepted or began; `requests(first, after)`: those of somebody the person has not accepted. Both the one whose last line says the latest time first; `first` at most 100 (30 where it is not given); a cursor is a PLACE in that order (the scalar `Place`: the time and the conversation, 24 bytes; a place of one list is a place of the other), so one that moves or goes does not make a cursor wrong. `knocks`: what `knocks()` answers.
- `conversation(conv)`: what `conversation()` answers, from what the plugin holds and from nothing else (a member's name and picture as Profiles last said them, however long ago); null where there is no such conversation. `messages(conv, last, before)`: the `last` lines (at most 100; 30 where it is not given) before the line numbered `before` (not given, or past the newest line: the newest), the oldest first; a cursor is a line's number in its conversation, typed; a line deleted for the person keeps its number and is not among them. The lines are the store's and not in memory: each open query keeps the chunks it read and reads them again only when ITS conversation changed (a count of each conversation's changes, compared before anything is read); a change in another conversation reads nothing of them.
- `opened(conv)`: the view opened a conversation. It is what `conversation()` starts besides answering (what is held for the other account's first chat key is looked at again, a direct channel is wanted, Profiles is asked for the names not known or not fresh); a query starts none of it, and what this brings is said by the open queries. It fails with `locked` where the queries do.
- NOT FOLLOWED: READ ON THE PERSON'S ACTION. While the node sends the plugin no events (`followed` is false) nothing of others arrives by itself, and nothing is read because time passed. `opened(conv)` then also reads, once, what the chain holds for the account that the plugin has not heard of: the read that is made when the events come back (`engine::catch_up`: the keys of the accounts it knows, what is held for an account's first key, and the inbox to its end). So does `refresh()`, the intent with no conversation, which the view sends when the person opens Chat or comes back to the list. What the read brings is taken as an event's would be, and the open queries and the events say it. While followed, `opened` does what it did and `refresh()` does nothing: the node is asked nothing. AT MOST ONE SUCH READ IS IN FLIGHT (`engine::refresh`): a call that comes meanwhile waits for it and ends as it ends, its failure too; where the call that read was withdrawn before the end, the one that waited reads. No timer and no retry: a read the node did not answer fails the call with the reason, and the next read is the person's next action. `refresh()` fails with `locked` where the queries do. What that read does not bring, when the events come back as little as here: the account's own key row where another device changed it, and what another device of the account acknowledged.
- Before `unlock`, and while the account signed in is not the one whose seed is open, the two lists, `conversation` and `messages` fail with `locked` (the field is null, the reason among the errors) and `status` says who is signed in and no more; the open query is answered again when the seed is opened. THE METHODS DO THE SAME: while the seed that is open is another account's than the one signed in, every method that answers or changes what is held fails with `locked` (one check, `engine::mine`), `status()` says who is signed in and no more, `card()` is the card of a device whose seed is not open, a knock is said to the account it came for (`knocks()`, the field `knocks`), and `peer_in` notes a knock and takes nothing else. Where no seed is open the methods say what they always said.
- `block` is 0 (nothing of a conversation is as of a block); `pending`: a conversation the answer shows holds a message that is `sending`; `followed`: the node sends the plugin the service's events now.
- WHEN a query is evaluated again: at each `changed` and each `status` a view is told, at a knock, at a sign-in, when the subscription begins to say something or ends, when Profiles says another name or picture of an account than was held, when a draft is set, and when the count of work that waits for a transaction is another. That count is looked at wherever the engine's lock is let go of, and at the three places that change it without the lock (an acknowledgement the chain refused or the node did not answer is put back; another device of the account acknowledged). An item goes to the view only where its bytes are not those of the item before. No clock, no timer.
- AN EVALUATION ENDS. The query is run over what is held; what it lacks of the store (the device's row, a conversation's chunks) is read, and it is run again. A run is given only what it lacks and was not given before in this evaluation; one that can be given nothing ends the QUERY with a failure whose words a view can show (`STUCK`: "Chat could not complete this answer: what it read for it was not what it lacked"). It is a fault of the plugin's, and the plugin does not read for ever over it. Nothing counts the runs.
- AN ACCOUNT IS SAID BY ITS NAME in a live answer and in a notice's title, from the names every plugin keeps (`psibase_client_plugin::names::kept`, gofractally/psibase#2880; Chat keeps none of its own). The answer is worded with the names that are had; the host is asked for the accounts it had none for, all of one answer together (64 a call, each account once in one evaluation), and it is worded again: no item is sent before the host has answered. What the host says for a number is taken only if it is a name of that number; an account it has no name for is said by the text of its number (`#` and 13 characters) and is asked for again at the next evaluation; a host that fails the asking fails the answer, in its own words. How large a field is (`TOO_MUCH`) is measured with the accounts as the item says them. The answers of the methods say an account by the text of its number, as they did: the host spells those.
- The read methods above stay until the page reads by queries.
Events that ARE emitted: `changed { conv }` (read that conversation's line and thread again; an empty `conv`: the list), `status` (what `status()` answers changed), `sync_wanted` (call `sync()`), `typing { conv, account, on }` (said over a verified channel by a member of the conversation; never by the chain).

### The client plugin as built (stages B and D): decisions

Transactions. A host signs a transaction only when a call of the app's PAGE is at its root (Supervisor
`host.ts`, `pageThatAsked`; `client-plugins.md`: one "a plugin starts of its own accord, from an event or a
timer, is refused"). Mail arrives in the subscription's task, so the plugin cannot acknowledge it or send a
receipt from there. It keeps the work (`status.pending`), says `sync_wanted`, and the page calls `sync()`, which
waits one second for more to gather and then submits ONE transaction. Every command of the page that makes a
transaction takes the waiting work with it. Counts, as the tests measure them:
- a message sent (to one account or to a group of up to 32): 1 transaction (`send`);
- a batch of received mails (up to 64): 1 transaction = one `ack` of all of them + one `send` per (conversation,
  sender) that is owed a `delivered` receipt (one receipt names up to 256 messages);
- reading (`mark_read`): 1 transaction (the `read` receipt); it rides with an `ack` that is waiting;
- the sender's device then acknowledges the receipt's mail: 1 `ack` transaction per batch. No receipt answers a
  receipt, a reaction is not receipted, and a conversation that is still a request gets no receipt at all (a
  stranger learns nothing), only the `ack` that frees the chain's row.
Every mail is acknowledged whatever became of it (stored, a copy, refused, held): a row the plugin will never
take must not come back at every start. Only a failure of the device's store or of the node leaves it.

Randomness. Every host gives a plugin WASI `random_get` (Supervisor `wasm-module.ts`, clpsi, Cli), so ids,
nonces, salts, the device id and the 64 bytes each `seal` takes come from it (`rand.rs`). `unlock` takes the
seed and nothing else.

Tables (persistent, on the device; `store.rs`). `Device` is plain: user -> this device's 16-byte id (needed
before the seed). Everything else is sealed: `Pin` (pinned keys, every version seen), `Conv` (a conversation's
line and counters), `Ops` (a group's signed log), `Chunk` (messages, 32 to a chunk), `Loc` (message id -> its
place), `Env` (the sealed envelope of every message taken, by sender and id: the replay set, and what own-device
reconciliation will serve), `Attach` (attachment bytes), `Pic` (a group's picture bytes, by group and SHA-256; only bytes a signed operation of the group's log names), `State` (the last-writer-wins map: `accept/`, `block/`,
`draft/`, `seen/`, `safety/`, `del/`), `Held` (envelopes waiting for a group's operations, at most 64), `Outbox`
(what is `sending`, `waiting` or `failed`, and what is held unsealed for a recipient's first chat key), `Meta` (receipts owed). A sealed row's key is the first 16 bytes of
SHA-256("psibase chat/1/rowkey" | store key | table | 0 | the row's own key), so the host sees neither accounts
nor conversation ids, and its value is `store::seal_row` (AES-256-GCM, a random nonce, AAD = table | key). With
another seed the rows are not found at all.

Receiving (`engine::place`). An envelope is unpacked within its carrier's bound, its sender's key pinned at
first use (re-read from the chain once if it names a version not pinned here), opened and checked by
`chat-core::receive` (signature, slot, conversation, membership), then asked of the replay set. A lower key
version than the pin is refused; a higher one is pinned, and a `safety` line is written and `safety_changed` set
in the conversation of two with that account until `acknowledge_safety`. A message of a group not known here, or
of a sender who is not a member here (yet), is HELD and tried again whenever group operations are applied; a
removed member's later message therefore never shows.

Groups. An operation is authored with `Group::make_op`, applied here exactly as a receiver applies it, and
mailed to the members before it; a member it adds gets the whole log (in parts of 128) and nothing said before.
A message is sealed to the members at that moment (one slot each, plus the sender's own), so a removed member
has no slot. An operation of the user's that loses a fork is issued again once.

Who is known (requests). Contacts never tells another app its list or whether an account is in it (its plugin
offers `pick`, `resolve`, `suggest` only). So "known" is what Chat itself has: the user opened or accepted the
conversation of two (`accept/<conv>`, a last-writer-wins entry), or shares a group that is no request. A first
message, or a group, from anybody else is a request: text and sender only, attachments neither listed nor
readable, no receipt, no sending, until `accept_request` or `open_dm`. Names and avatars are Profiles' (`profiles`,
50 at a time, answers kept 60 s; Profiles asks the user once, in its own view, whether Chat may read them, and
until then names are blank and it is not asked again for 30 s). `people` asks Contacts to `resolve` the filter
(Contacts asks the user once, in its own view, whether Chat may look names up; refused: the list is Chat's own).

Alone, and to an account that is not there yet (`engine::send_body`, `release_held`). Three outcomes of a send:
- NOBODY ELSE (`to` empty: a group whose only member is the user, or `conv::dm(me, me)`, "Notes to self"): the
  message is sealed to the user's own key (one slot) and kept in `Env`, as every message is, so that own-device
  sync will carry it like any conversation's; no outbox row, NO TRANSACTION, no fuel. Making a group of one costs
  no transaction either (the Create is kept in `Ops`; there is nobody to send it to). The receive rules already
  take such an envelope from another device of the account (core tests: `dm(me, me)` when the signed slots
  include `me`; a group's message from its only member).
- A RECIPIENT HAS NO CHAT KEY (the account exists and never opened Chat): nothing can be sealed to it, so the
  `Message` itself is kept in the outbox (`code::HELD`; the row is sealed at rest like every row, and a held row's
  bytes are never handed to a carrier), its line `waiting` with a note. `release_held` asks the chain for the
  keys of the recipients of what is held, seals what can be sealed now (the same id and time) and makes it
  `sending`: at start and whenever events may have been missed (`catch_up`), in `sync`, on the chain's
  `KeysChanged` for such an account, and when the conversation is opened (`conversation`). After 30 days
  (`HELD_MS`) the line is `failed` ("... did not open Chat in 30 days, so this was never sent") and nothing is
  sent by itself any more; `retry` holds it again, or seals and sends it if there is a key by then. This is the
  decision of KEYS-DESIGN.md ("held, not refused") built on today's keys: when an account's root key lets a
  sender derive the key at once, `pin_missing` finds a key and nothing is ever held, with no change above it.
- Otherwise as before: sealed to the recipients and the user's own slot, `sending`.
DECIDED: A GROUP DOES NOT HOLD. `create_group` and `add_members` refuse a member with no chat key ("... has no
chat key yet: an account can be added to a group after it has opened Chat"). Holding an Add would make an
account a member in every device's log while it can open nothing, every later message would have to be held or
sent without its slot, and the log it is owed would have to be re-sent in order: not simple, so not done. The
picker says "can be added after they open Chat".

The carrier seam (`carrier.rs`), for the direct carriers and calls. `carrier::route(&OutRow) -> Route`
(`Mailbox` | `Wait(why)`) decides which carrier takes a sealed message; a direct carrier adds `Route::Direct`
there. A carrier reports with `engine::carried(id, Carried::Sent | Failed(why))`; the direct carrier with
`engine::acked(id, account)` and `engine::unacked(id)`. What a carrier received goes to
`engine::place_from(identity, bytes, carrier, source)` (the same pipeline; `source` is the mailbox, a peer's
channel, or an own device's), and `engine::offer_waiting()` hands over the `waiting` messages when a channel
is verified. `carrier::mailbox` /
`send_args` / `ack_args` / `set_keys_args` are the chain carrier.

Known limits. Two devices of one account become equal only while both are open and connected (see "Local store
and own-device state" for what does and does not converge): the mail is addressed to the others only, so a
device that was closed learns what the other sent when the two next meet. A group log longer than 128 operations reaches a new
member in parts; a part whose author joined after operation 128 is held until the earlier part is applied. A
group operation signed at a key version this device never saw and the chain no longer has cannot be verified.

## Owner's corrections received during the build (binding; stage C)

1. Introductions between two ONLINE parties need NO transaction. Each account's public Profile names its preferred
   provider (a node's origin; Profiles gains the field: service, query, UI; default = the provider the person
   signed up at / is using). A caller reads the callee's profile, goes to THAT provider, which passes the sealed
   offer to the callee's live connection(s); the answer returns the same way. Nothing stored, block production
   untouched. Prove an introduction + WebRTC connect with ZERO transactions. The transaction-emitted live event
   (`chat::signal`) stays only as the labelled fallback. Presence ("is B connected here?") comes from the same
   service, shown only to accounts B has in Contacts. "You have a message" to an online receiver goes over the
   direct channel or the introducer, never a transaction; only the stored offline message is a transaction.
   Report the measured cost per connection for both adapters.
2. The introducer is a GENERAL, APP-SCOPED building block, a package of its own, nothing Chat-specific in it:
   an address is (account, app); the node forwards a blob from (A, app X) only to live connections of (B, app X),
   never across apps (cross-app goes through the client's plugin/supervisor path). Parts: a node-local forwarding
   service (name must not collide with XPeers) and a small API any app uses: `present()`, `isPresent(account)`
   (Contacts-gated), `send(account, bytes)`, `onMessage`, and on top `connect(account)` -> a verified WebRTC data
   channel (authenticated key exchange keyed by the two accounts' per-app keys; same-account devices keep the
   shared-key form) and the ICE-server lookup. How the server knows the app: the page's origin on a same-provider
   connection; a request signed with the caller's per-app key from another provider. Socket ownership: one per app
   page now, or one in the supervisor multiplexed per app (decide, justify, write up the other as an open decision).
   Tests must show the scoping: (A, chat) cannot reach (B, otherapp); a forged app label is refused; presence of
   (B, chat) says nothing about (B, otherapp). Caps: blob size (a few KB), per-sender rate, only to accounts that
   have the sender in Contacts or as a counted "request".
3. FINAL on who knows the app (replaces the origin/per-app-socket options in 2): "supervisor is the router and the
   one that testifies as to apps source, no subdomain checks". ONE connection per account to the provider, owned by
   the SUPERVISOR, which routes incoming blobs to the app they are for and is the sole witness of the sending app.
   The node-side service takes the app label the supervisor states on a connection authenticated as the account;
   it checks no Origin and no subdomain. (a) Apps reach the building block only through the supervisor (a
   plugin/supervisor call), never by a socket of their own. (b) A page of app X asking to send as app Y is refused,
   and X never receives a blob addressed to Y (tests). (c) A caller from another provider: the request to the
   callee's provider is made by the caller's supervisor, authenticated as the caller's ACCOUNT, carrying the
   supervisor's app label; state exactly what the callee's provider verifies, and that the label rests on the
   caller's supervisor as it does for sign-in. (d) An introduction for an app whose frame is not open: the
   supervisor holds it briefly and tells the dock, which shows it in ITS OWN surface (badge or ring sheet; no app
   content in the bar) and opens the app's frame; define the dock<->supervisor message and a per-app user setting
   "may reach me when closed" (default on for Chat calls). (e) The service-side scoping tests still apply, with the
   label coming from the supervisor.
4. WORD CORRECTED: in 3, "supervisor" means HOME'S DOCK (packages/user/Home, the shell that frames every app), not
   the Supervisor app/plugin host. The dock owns the ONE connection per account to the provider, routes, and is the
   witness of the sending app. (a) Apps reach the building block through the dock over the existing dock<->app
   message channel (common-lib dock helpers, the `{dock:1,...}` messages); the peer API (present, isPresent,
   send/onMessage, connect) is added there for any framed app. (b) The dock knows the app by WHICH FRAME IT CREATED
   (event.source matched to the frame it opened for that app) and states that label to the provider's service on a
   connection authenticated as the account; the service does no origin/subdomain check; a frame of app X cannot
   make the dock speak as app Y (test), and a message for Y is delivered only to Y's frame. (c) An introduction for
   an app whose frame is not open is held by the dock, shown in the dock's own surface, and the dock opens the
   app's frame; "may reach me when closed" is a per-app DOCK setting (Home settings, kept as the account's settings
   are). (d) An app opened outside the dock has no access to the building block: a clear error, no second path.
   (e) How the dock's connection is authenticated as the account: determine from how Home knows who is signed in
   today, and state exactly what the provider's service verifies.

## Work queue from the owner after first use on :8380 (in order; none dropped)

1. Contacts approval dead end (no button for `resolve`); Chat asks only on an explicit name search; first-run prompt list.
2. (A) A group may be created with only its creator, members added later; "Notes to self" (1:1 with one's own account).
   BUILT (core tests, plugin tests `tests/solo.rs`, page tests, `e2e/solo.mjs`).
   (B1) Any EXISTING account is recognised in the picker: no such account / exists but cannot receive sealed
   messages yet (say what happens) / ready; one's own account is listed. BUILT: the query `accountsOf`, the
   picker's three cases, and the message to an account with no key held until it has one (above).
   (B2) Account-level ENCRYPTION ROOT public key, published once by the dock/vault, from which anyone derives the
   per-app public key by a public tweak, so a sender can seal to an account that never opened the app; a general
   building block beside the introducer; no dual path. Build only whole; else a concrete design (KEYS-DESIGN.md).
   (C) "We don't need a 'group with only me' button, it should just pre-populate the group with me, and have a +
   button... also, where do I set the group icon?" BUILT: the New group form starts with its maker in the member
   list ("You", not removable), "+" opens the same picker, Create needs only a name, the cap is said only when
   reached; a group has a picture (above, "A group's picture"), chosen in the form and changed or removed by any
   member on the group's sheet (core tests, plugin tests `tests/pictures.rs`, page tests, `e2e/group-picture.mjs`).
3. Stage C (direct channels over the dock's introducer, typing, receipts, own-device convergence), stage E (calls).
4. Stage G, public rooms: registry on chain (name, title, description, branding, creator, admins, bans, keeper),
   landing page "Rooms" with the person's conversations one press away, a room page, lines signed and checked
   against the registry, NOT sealed ("Public: anyone on <network> can read"), mesh among present members (capped),
   history from present members, nothing of a room's lines on chain; the room transport an interface; CLI: list
   rooms, show a room, say a line. Larger rooms (node fan-out, an orderer, history in Files, proof-of-account
   gating) are a later stage. Open decisions reported, not decided: who may create and what it costs, what
   "featured" means, name squatting, charging or gating membership.
5. Stage F: terminal view, phone-width pass, dark/light, README.
