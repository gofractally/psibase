# Chat, step 1: working design (the brief the parts are built to)

Signal-like messenger for accounts of a psibase network: people and small groups, text, inline attachments,
1:1 and small mesh calls. End to end encrypted and authenticated by chat keys that each account publishes with a
transaction it signs. This file is the contract between the crates; the README is written from it at the end.

## Parts

| Part | Crate / dir | Holds |
|---|---|---|
| service `chat` | `service/` | key directory, sealed mail with a self-destruct time, live events (push, fallback signalling) |
| queries `chat+1` | `query-service/` | pql: keys, own inbox |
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
`what` = Create { name, members } | Add { members } | Remove { members } | Leave | Rename { name }`.
`prev` = SHA-256(pssz(previous SignedOp)), zero for Create; the signature is over SHA-256("psibase chat/1/op" | pssz(Op)).
Rules: Create is seq 0 and makes `by` the admin and a member; any member may Add (up to the cap) and Rename;
only the admin may Remove others; anyone may Leave (the admin leaving passes admin to the longest-standing member).
An op is applied only if seq = head+1, prev matches, `by` is a member at that point and its signature verifies under
its pinned key. Two ops with the same seq: the one with the smaller SHA-256 stands (the other's author re-issues).
A Group message goes to (members before ∪ members after); an Add sent to the new member carries the whole log.
A message to a group has a slot for each CURRENT member only, so a removed member has no slot in later messages;
a receiver drops a group message from an account that is not a member at its own log head.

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

### ICE servers

`ice_servers()` (page): async, returns `{ stun: string[], turn: [{ urls, username, credential, expires }] }`; today
empty lists; the future node endpoint is ONE constant (`/common/ice-servers`, not fetched while the constant
`ICE_FROM_NODE` is false). Empty = host candidates only. The UI says "direct" or "relayed" from getStats.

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

## Who is who

Names and avatars come from Profiles; "who do I know" from Contacts. A first message from an account that is
neither a contact nor already accepted lands in Requests: sender name and text only, attachments not shown or
decoded, until accepted (a last-writer-wins entry, so every device agrees).

## The client plugin's API (what both views use; JSON at the page, bytes as hex)

The plugin is the brain; a view owns only what its host alone has. All lists are connections (`Page` in).

Identity
- `status() -> { user, unlocked, published, key_version, device, introducer: "provider"|"chain"|"none" }`
- `unlock(seed)`: the 32-byte seed the view opened with the vault. `make_seed_needed() -> bool`; `publish_keys()`: `setKeys` if the chain row is absent or differs.
Conversations and messages
- `conversations(page) -> Connection<ConvLine { conv, group, peer, title, last_text, last_at_ms, last_from, unread, request, safety_changed, online, waiting }>` (newest first)
- `conversation(conv) -> ConvInfo { conv, group, title, admin, members: [{ account, name, nickname, avatar, online }], request, safety_changed, draft }`
- `messages(conv, page) -> Connection<MessageLine { id, from, mine, sent_ms, kind: "text"|"missed"|"group"|"safety", text, reply_to, reply_preview, reactions: [{ emoji, by: [account] }], attachments: [{ index, name, mime, size }], state: "sending"|"waiting"|"sent"|"delivered"|"read"|"failed", note }>`
- `attachment(conv, id, index) -> bytes` (refused for a conversation that is still a request)
- `send_text(conv, text, reply_to, attachments: [{ name, mime, bytes }]) -> id`; `react(conv, target, emoji, on)`; `delete_for_me(conv, id)`; `mark_read(conv)`; `set_draft(conv, text)`; `typing(conv, on)`
- `open_dm(account) -> conv`; `create_group(name, members) -> conv`; `add_members(conv, members)`; `remove_members(conv, members)`; `rename_group(conv, name)`; `leave_group(conv)`
- `accept_request(conv)`; `decline_request(conv)`; `acknowledge_safety(conv)`
- `people(filter) -> [{ account, nickname, name, avatar, has_chat_key }]`: Contacts' entries with Profiles' names, and the exact account typed if it exists
Carriers (the page reports, the plugin decides)
- to the page (events): `rtc_offer { cid, account, device }` (make an offer), `rtc_answer { cid, account, device, sdp }` (take this offer, make an answer), `rtc_accept { cid, sdp }` (take this answer), `rtc_send { cid, bytes }`, `rtc_close { cid }`, `intro_send { to: [account], provider, bytes }`
- from the page: `rtc_local(cid, sdp)` (the offer/answer it made, ICE gathered), `rtc_open(cid, fp_local, fp_remote)`, `rtc_frame(cid, bytes)`, `rtc_closed(cid)`, `rtc_failed(cid)`, `intro_state(up)`, `intro_frame(bytes)`, `presence(accounts: [{ account, online }])`
Calls (media is the page's; who may ring whom, state and verification are the plugin's)
- `call_start(conv, video) -> call`; `call_accept(call)`; `call_decline(call)`; `call_hangup(call)`; `call_sdp(call, cid, kind, sdp, fp_local, fp_remote)`
- events: `call { call, conv, from, video, state: "ringing-out"|"ringing-in"|"connecting"|"active"|"ended", reason, verified, peers: [{ account, cid, verified }] }`, `call_sdp { call, cid, kind, sdp }`
Other events: `changed { conv }` (read that conversation's line and thread again), `typing { conv, account, on }`, `status`.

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
