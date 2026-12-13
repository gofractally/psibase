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
| client plugin | `client-plugin/` + `api/` | the app: the account's keys as its vault uses them, store (persistent tables, sealed), conversations, transports' logic, chain I/O. Its API is the UI, for the page and the terminal alike |
| web view | `ui/` | draws; owns only what only a browser has: RTCPeerConnection / data channels / media, the introducer socket, the vault's seal/open call, file pickers |
| terminal view | `cli-view/` | lists conversations, shows one, sends text |
| introducer | `packages/local/XIntro` (if buildable) | node-local, no transaction: presence and passing sealed introductions between live sockets |

## Keys

- THE ACCOUNT'S KEYS IN CHAT ARE ITS OWN, FROM ITS PASSKEY (KEYS-DESIGN.md). Every account publishes two key roots
  (the service `key-roots`; the platform does it at sign-in); anybody derives the account's two public keys in
  Chat from them (`psibase_app_keys`: secp256k1, compressed, 33 bytes), and only the account's vault derives the
  private halves, which never leave it. Chat makes no key, keeps none, and publishes none.
- Suite 2: secp256k1. A slot is the vault's KEM (ECDH + HKDF-SHA-256, bound to the network, the account, the app
  and the message type's context `chat/<type>/<schema version>`) and AES-256-GCM; a signature is the vault's ECDSA
  (RFC 6979, low S, 64 bytes r||s) over a digest bound the same way. The plugin asks the vault through the host:
  `app_sign` for what `chat-core` says is to be signed, `app_decap` (ONE call for a page of the inbox) for the
  slots of envelopes whose signature verified, `app_secret` once for the key of this device's store.
- Peers PIN `(version, enc, sign)` per account on first use, from the directory of key roots; a later version of
  the roots (the account was set up again with another passkey) is accepted and the conversation shows "safety
  info changed" until the user acknowledges it; a lower one is refused.
- An account that has published no roots yet (it has not signed in since accounts have them) can be written to:
  the message is held on the sender's device ("Waiting for @name to sign in") and sealed when the roots appear.
- The service keeps no keys and checks none (table 0, the old key directory, is retired).

## Formats (all pssz; defined once in `chat-core::wire`)

```
Sealed   { suite: u8 (2), from: Account, from_version: u32, slots: Vec<Slot>, nonce: [12], text: Vec<u8>, sig: [64] }
Slot     { to: Account, version: u32, wrapped: [81] }        // psibase_app_keys::seal_to(to's key in Chat): a one-time public key [33] of this slot's own, then
                                                             // AES-256-GCM(content key) [48] under the KEM's secret; context = "chat/<mail|intro>/2/slot/" | from u64le
sig      = the vault's signature of `from` (app_sign) over SHA-256(pssz(Sealed with sig zeroed)), context "chat/<mail|intro>/2"
text     = AES-256-GCM(content key, nonce, pssz(Message)), AAD = SHA-256(pssz(header fields: suite, from, from_version, slots))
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

- Every slot has a one-time key of its own. The sender has a slot of its own (its other devices). Mail of suite 1 (the build before) is refused before any key is looked up and acknowledged: it is not read.
- A receiver shows nothing before: the signature verifies under the PINNED sign key of `from` at `from_version`;
  its own slot opens; `Message.conv` is a conversation that `from` is a member of at the receiver's membership
  state (a 1:1 id is derived, below); `id` was not seen before (replay) — a second copy is dropped silently.
- Conversation id: 1:1 = first 16 bytes of SHA-256("psibase chat/1/dm" | min(a,b) | max(a,b)) (accounts as u64 LE);
  group = 16 random bytes chosen by the creator.
- No double ratchet and no shared long-lived group key: every message is fanned out to each member's long-term key
  with a fresh ephemeral key. (A ratchet conflicts with keys that are the same on every device and derive from
  the passkey.) Consequence, stated in the README: no forward secrecy against a later compromise of an account's
  passkey; compromise of one message key exposes one message.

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

The servers are `dock.peer.iceServers()` and nothing else (the dock's answer: see below);
the page has no list of its own. `Rtc.route(account)` is "direct" or "relayed" from the candidate pair in use;
the head of a conversation says "Relayed" in place of "Direct" where a server carries a member's channel.

#### The ICE list: two sources, merged by the dock (owner's rulings, 2026-12-12)

RULING 1 (host-run): STUN and TURN are run BY HOSTS, a door of the host's node. Chat builds no credential service
and names no server. THE CONTRACT (the Hosts work, branch claude/hosts, XFILES.md "The relay"):

- `GET https://x-files.<domain>/v1/ice`, `Authorization: Bearer <host session token>` → `{ urls, username,
  credential, expires_ms, refresh_ms }`; in the store library `HostStore.ice()` → `{ urls, username, credential,
  expiresMs, refreshMs } | null`. null / 404 `no-relay`: that host runs no relay, which is normal: the next is asked.
- WHICH HOST: the hosts of the person's ordered list whose listing offers a relay, in order; the first that
  answers. Each side of a call uses ITS OWN host's relay.
- The credential lasts an hour. ASK AGAIN at `expiresMs - refreshMs` (ten minutes before the end) and hand the new
  entry to the connection (`pc.setConfiguration`). A call already connected through the relay is said not to be cut
  when its credential ends (only new allocations need a fresh one): TURN behaviour as documented, NOT TESTED,
  there is no relay on this machine.
- ERRORS: 429 `over-allowance` → `no-allowance` ("This month's transfer at your host is used: the call goes on
  without its relay"); 429 `too-often` → keep the credential already held, no failure; the host's challenge not
  verified, or no answer → that host is not used, `host-unreachable`; no listed host offers a relay → `no-host`.
- NOT LIVE: the door needs a host session, which today only the Files plugin can open, for the app `ipfs`. The
  dock cannot open one for itself until the hosts' session module is shared; hosts outside the network's domain
  are reachable only through Home's approval path (ruling pending). `hostIce` stays "none".

RULING 2: "users should be able to configure/enable public/third-party stun/turn so they are not locked in". So
the one function, `dock.peer.iceServers()`, gives the MERGE of (1) the person's host's servers and (2) THE PERSON'S
OWN LIST. (2) is built; (1) is not asked yet (`ICE_SERVERS_LIVE` false; Home ui/src/main.ts `hostIce` is the one
place it will be asked).

- WHERE: a setting of the PERSON, not of Chat: every app that connects devices directly gets the same answer
  through the dock. It is one key (`relays`) of the dock's settings, kept as those are: the sealed file
  `@<account>/apps/home/preferences` in the account's own files (a relay's password is a secret; of the dock's
  settings only the preferences are told to other pages). Screen: Home > Settings > Connections. Code: Home
  ui/src/relays.ts (pure: validation, merge, the words), relay-test.ts, peer.ts op `ice`, main.ts
  `connectionsPanel`.
- DEFAULT: EMPTY AND OFF. Nothing is preset or suggested; the format is shown with example.com. Adding a server
  sends it nothing.
- PER SERVER: a switch (off = kept, handed to nobody), Test, Remove. ORDER: "Try first: my host's relay / my own
  servers" (the order of the lists handed over). RELAY ONLY: the person's address is never shown to the other
  side: the app must connect with `iceTransportPolicy: "relay"`, and where there is no relay it does not connect
  and says so.
- WHAT IT MEANS, in the screen's words: "A STUN server learns the address your device is seen at. A TURN relay
  sees the addresses of the people you call and how much is sent, never what is said: that stays sealed between
  the two devices."
- VALIDATION: `stun:`, `turn:`, `turns:` only; a host's name or number; port 1..65535; `?transport=udp|tcp` for a
  relay only; a relay needs username and password (the browser takes no relay without), a STUN server takes
  neither; no server twice; at most 8.
- TEST: the only time a server is contacted outside a connection: the person's press, a gather with that server
  alone, the result in plain words.
- WHAT AN APP IS HANDED: `{ stun: string[], turn: [{ urls, username, credential, expires, refreshAt (both seconds
  since 1970; 0: never), from: "host" | "own" }], relayOnly: boolean, hostFailure: null | "no-host" |
  "no-allowance" | "host-unreachable" }`. The host's entry (its addresses, one credential) is ADDED to the person's
  own, never in their place, as one entry among the relays. A host that fails takes nothing from the person's own
  servers, so the function does not reject for it. The app asks again at the earliest `refreshAt`.
- THE CALL SCREEN SAYS THE PATH IN USE: direct / via your host's relay / via your own relay server (from the
  candidate pair in use, matched to `from`).
- OUR RUNS STILL USE NO PUBLIC OR OUTSIDE SERVER: unit tests of the merge and validation, and the walk
  (Home ui/e2e/connections.mjs) asks only a STUN responder it starts on this machine. There is no TURN relay on
  this machine: a relayed connection has not been run by anybody here.

OPEN, for the owner: (a) the dock hands the list (with a relay's password) to any app of the account's dock that
asks; narrowing it to apps the person allowed, as for the camera, is one line in Home's peer.ts.

NOT ON THE DEVICE: the dock's settings have a copy on the device (localStorage) for the first picture; `relays` is
left out of it (Home desk.ts `deviceCopy`), so the servers and a relay's password are only in the sealed file and
in the page's memory, and a change of them is written to the file at once. Until the file is read (a locked vault)
an app is handed no server of the person's.

#### The ICE list as Chat's page takes it (the contract assumed; `ui/src/rtc/ice.ts`)

NO PUBLIC OR THIRD-PARTY STUN/TURN SERVER IS NAMED ANYWHERE in Chat, its tests or its walks. The list comes from
ONE function on the page side, and that function asks the dock and nobody else:

```ts
type IceSource = () => Promise<IceServers>;          // dock.peer.iceServers
type IceServers = {
    stun: string[];
    turn: { urls: string | string[]; username: string; credential: string;   // "" and "": none
            expires: number;            // seconds since 1970; 0: does not expire
            refreshAt?: number;         // seconds since 1970: ask again then; 0 or absent: never
            from?: "host" | "own" }[];  // absent: "host"
    relayOnly?: boolean;                // absent: false
    hostFailure?: null | "no-host" | "no-allowance" | "host-unreachable";   // absent: null
};
iceFor(source: IceSource): Promise<IceList>          // never rejects
type IceList = { config: RTCConfiguration; turn: { urls: string[]; from: "host" | "own" }[]; relay: boolean;
                 relayOnly: boolean; blocked: boolean; expires_ms: number; refresh_ms: number;
                 failure: IceFailure | null };
```

(The four fields a dock may not say are optional in Chat's type so that the page builds against the dock's
answer as it was and as it is; an absent one means what is written beside it.)

- ASKED AT THE START OF EVERY CALL, in the press that starts or accepts it (after the microphone was had), and for
  every data-channel connection. Never kept for the session.
- EXPIRY AND REFRESH (`iceKeeper`, one for each call): each relay's entry may say `refreshAt` (seconds since 1970;
  0 or absent: never; a host's credential lasts an hour and its `refreshAt` is ten minutes before the end). The
  list is asked for again at the EARLIEST non-zero `refreshAt`, never sooner than `REFRESH_LEAST_MS` (5 s) after
  the last ask, for as long as the call lasts; after a host's failure, `RETRY_MS` (120 s) later. A host's entry is
  ONE entry whose `urls` holds its STUN and TURN addresses together and is handed to the connection whole. BUILT:
  the new list is put on every connection of the call with `pc.setConfiguration`, and a connection made later in
  the call (somebody joins) starts with it. An answer that lost its relays through the host's failure does not
  take away relays whose credentials still hold. ONLY PREPARED: an ICE RESTART. A restart needs a new offer and
  answer, which would have to be sealed, signed and sent as the first were, and no signal for that exists (calls
  never renegotiate). So a call whose relay allocation dies mid-call ends as a failed connection; it is not
  repaired. (`setConfiguration` gives the browser the new credential for allocations it makes from then on.)
- THE HOST'S FAILURE IS TYPED and is not an error of the call: `hostFailure` "no-host" (the account lists no host),
  "no-allowance" (its host gives this account no relay), "host-unreachable" (no answer). A REJECTION of the whole
  request is read as "host-unreachable", and so is a failure with a name this page does not know. The person's own
  servers still hold. Where there is then NO RELAY AT ALL, the call goes on with the devices' own addresses and its
  screen says in plain words: "No relay available: this call works only where the two devices can reach each other
  directly, such as on the same network." No raw error text reaches the screen. WHERE THE LIST IS SIMPLY EMPTY AND
  NOTHING FAILED (today), THAT LINE IS NOT SHOWN: an empty list is the design, not a fault. "no-allowance" is
  also said by itself, whatever else carries the call: "This month's transfer at your host is used: the call goes
  on without its relay." Each side of a call uses its own host's relay.
- RELAY ONLY (`relayOnly`): connections are made with `iceTransportPolicy: "relay"`. With no relay server there is
  nothing to connect through: the call is NOT ATTEMPTED (the media is released, the plugin is told nothing) and
  the typed screen says "Relay only is on in Settings and there is no relay server: this call cannot connect." A
  data-channel connection is not attempted either (messages go by the mailbox).
- THE PATH IN USE is said on the call's screen from the connection's own statistics (`relayOf`, `pathSaid`):
  "Direct"; "Via your host's relay" / "Via your own relay server" where this device's candidate of the pair in use
  is a relay, by matching the candidate's `url` to the entry it came from (where the browser gives no url: the one
  source that has relays); "Via a relay" where it cannot be told, or the relay is the other side's.
- Tested with a fake clock and no server: `ui/src/rtc/ice.test.ts`, `ui/src/rtc/media.test.ts` (names used:
  `relay.host.example`, `127.0.0.1`; nothing is contacted).

## Calls

THE DESIGN BEFORE THE BUILD (kept for the record; replaced by what follows): media on the data channel's own
connection, renegotiated; a signed `CallBind` after the fact; `Missed` after 30 s.

### Calls, AS BUILT

**One connection for each pair of a call, of its own** (a "leg"), not the data channel's connection renegotiated.
Why: a call rings on every device of the callee and is answered on one, which may have no channel to the caller;
the two fingerprints can be signed in the call's own offer and answer, before anything connects, with no second
round; hanging up closes the leg and leaves messaging as it was; and a data channel's connection never has to be
renegotiated under traffic. Every leg has an audio and a video transceiver from the start with NO track on
either, so mute, camera on/off and making an audio call a video call are `replaceTrack` and a small `Media`
signal: NO DESCRIPTION IS EVER RENEGOTIATED, so nothing new has to be signed during a call.

**Signals.** Every signal of a call is ONE sealed, signed envelope (schema version 3; `call-bind` is REMOVED, its
binding is inside the offer and the answer): `call-offer` (`CallOffer { video, join, fp, sdp }`), `call-answer`
(`CallAnswer { video, fp, offer_fp, sdp }`), and `call` for the rest (`Ringing`, `Decline`, `Busy`,
`Hangup(reason)`, `Taken { device, accepted }`, `Media { audio, video }`, `Roster { parties }`). Each opens to a
`Message { body: Call(CallSignal { call, conv, what }) }`. To ONE device a signal goes over the verified data
channel to that device where there is one, else through the dock's introducer to its instance (in `part`s above
one blob). To an ACCOUNT (the offer, `Taken` to one's own devices, the caller giving up) it goes over every
verified channel to it AND through the introducer to the account; copies are dropped by message id. A call makes
NO TRANSACTION and uses no chain signal: both sides need Chat open in the dock. (The one transaction a call can
cause: nobody of the callee has Chat open, so the caller leaves a `Missed` mail in the mailbox.)

**How a call is authenticated (exactly).**
1. BYTES SIGNED. The offerer's page makes the offer; `call::make_offer` reads the DTLS certificate fingerprint out
   of the very SDP text that is sent (every `a=fingerprint:sha-256` line; they must all be the same 32 bytes, and
   no other hash may be named) into the field `fp`. The `Message` is sealed to the other account's key in Chat
   (its `enc` child from its key roots; and to the sender's own for its devices) and the account's vault signs
   (`app_sign`) SHA-256("psibase chat/2/sealed" | pssz(`Sealed` with `sig` zeroed)) under the context
   `chat/call-offer/3`. The signature therefore covers the ciphertext of the SDP, of `fp`, of the call's id, the
   conversation, the sender's device and the time. The answer is the same under `chat/call-answer/3`, and carries
   the answerer's `fp` AND `offer_fp`, the fingerprint of the offer it answers: both ends in one signed record.
2. TYPE. A 32-byte SHA-256 certificate fingerprint, twice (as the SDP's own line and as the pssz field).
3. CHECKS ON RECEIPT (after the signature verified under the sender's PINNED key, the time is within `FRESH_MS`
   = 120 s, and neither the message id nor the call id was seen): `check_offer` (field == what the SDP names);
   `check_answer` (field == what its SDP names, and `offer_fp` == the fingerprint THIS device signed).
4. THE COMPARISON. When a leg's connection reaches `connected`, the page reads the fingerprints out of the two
   descriptions THE CONNECTION USES (`currentLocalDescription`, `currentRemoteDescription`) and reports them
   (`call_connected`). The plugin compares (`call::check_connection`): local == what this account signed, remote
   == what THE OTHER ACCOUNT signed. A browser completes DTLS only with the certificate its remote description
   names, so equality here means the encrypted connection ends at a certificate the other account's key signed.
5. WHEN MEDIA STARTS. Only after that check does the plugin say the leg is `verified` (the `call` event). Only
   then does the page put the microphone's and the camera's tracks on the senders (`replaceTrack`), hand the
   remote stream to the screen and play it, and only from that word is "verified" drawn. Before it: transceivers
   with no track send nothing, and what arrives is held by nothing that plays.
6. ON MISMATCH. The plugin sends `Hangup(UNVERIFIED)`, tells the page to close the leg (`call_close`), and the
   call ends with reason "unverified": "the connection was not between the keys the accounts signed. Nothing was
   sent or played." Tested: plugin `tests/calls.rs`, core `tests/call.rs`, page `rtc/media.test.ts`.

**Ringing and stopping.** `RING_MS` 45 s. The offer goes to the ACCOUNT: every device of the callee that has Chat
open rings and says `Ringing`. ACCEPT on one: `call-answer` to the caller's device, and `Taken { accepted: true }`
to the callee's own account: its other devices stop ("Answered on another device"); a second device that answers
late is told `Hangup(ELSEWHERE)`. DECLINE on one is the account's answer: `Decline` to the caller ("Declined") and
`Taken { accepted: false }` to the own devices ("Declined on another device"). THE CALLER GIVES UP or its 45 s
run out: `Hangup(CANCELLED | TIMEOUT)` to the account, every device stops ("Missed call"); a device also stops by
itself `RING_GRACE_MS` (5 s) after the 45. BUSY: a device in a call answers `Busy` and does not ring; the caller
ends "Busy" and tells the account's other devices to stop. THE CALLER'S OWN OTHER DEVICES are never told of an
outgoing call and never ring. `CONNECT_MS` 30 s from accept to a verified leg, else "failed".

**Glare** (each calls the other at once): THE OFFER OF THE LOWER ACCOUNT STANDS (`call::my_offer_stands`: account
numbers compared). The higher account withdraws its own (`Hangup(GLARE)`, no line written) and answers the other's
at once without ringing. The same rule decides two devices of a group call that offer each other a leg at once.

**Group calls: a mesh, at most `MAX_CALL_PARTIES` = 4.** Every device sends its sound and picture separately to
every other (n-1 uplinks and n-1 decodes each), with no server in the middle that could mix or forward: at 4 that
is 3 uplinks, which a phone on a home uplink still carries with video; at 5 and above the uplink and the decoding
grow past what small devices do well, and a forwarding server would have to be trusted with (or be blind to) the
media, which is another design. A group of more than 4 members is told "Group calls are limited to 4 people" and
nobody is rung. JOIN AND LEAVE: when a leg is verified each side sends its `Roster`; a device offers a leg
(`join: true`, straight to that device, no ringing) to every party it has none with, so every pair ends up with
its own verified leg. Leaving closes one's legs (`Hangup(LEFT)`); the rest go on. A member not in the call sees
"A call is on in this group" (`ConvInfo.call_on`, kept 4 h at most) and `call_start` joins it. The last one out
tells the members who were not in it that it is over.

**Call lines and history.** What became of a call for an account is an entry of the account's reconciled STATE
(`call/<conv>/<call>` = pssz `CallLog { from, video, outcome, at_ms, secs, peer }`), carried between the account's
own devices by the same state path as read marks; of two entries the GREATER (outcome, seconds) holds (missed <
no answer < cancelled < busy < declined < answered), so a device that only saw it ring agrees with the one that
answered. The conversation's line (kind `call`, id = the call's id) is drawn from that entry: "Call, 3 min 12 s",
"Video call, 45 s", "Missed call", "Declined call", "No answer to your call", "Cancelled call", "Busy: your call
was not taken", each with the time it rang. A missed call counts as unread.

**The page** (`ui/src/rtc/media.ts`, `ui/src/components/calls.tsx`). The microphone (and camera) is asked for in
the press, BEFORE the plugin is told anything; where it cannot be had the press ends in a typed `MediaRefused`
("blocked": the frame may not use them, i.e. Chat is off under "May use the camera and microphone" in Home's
Settings; "denied"; "none"; "in-use"; "unsupported"; "no-relay") and a screen says which, and how to allow it.
No call is half-started. Screens: the incoming sheet; the call's own screen (the other side large, this device's
camera small, name, time, "verified", round 56 px controls with their words); a bar that leads back while
something else is looked at (the sound is played by elements that are not part of the screen); a line that says
how it ended. "Flip" only with more than one camera. Where the sound goes (speaker, earpiece, headset) is offered
only where the browser has `setSinkId` and more than one output; elsewhere the screen says that the device's own
controls decide. NOTHING OF A CALL IS IN THE DOCK'S BAR.

**Nothing is allowed until the person allows it (key-roots review; Home `MEDIA_DEFAULT`, `REACH_DEFAULT` are
empty).** An app is a name on the chain, so no name has the camera and microphone, or is reached while closed,
unasked: the person turns Chat on in the dock's Settings ("May use the camera and microphone", "May reach you when
closed"), where an app whose page asked to be present has a row. Chat cannot turn either on, and neither fails
silently. THE CAMERA AND MICROPHONE: a call button, before any grant, ends in the "blocked" screen: "No app may use
them until you allow it", what to turn on, that it holds from the next time Chat is opened (the frame's `allow` is
read when the frame is made), and "Open Settings". REACHED WHILE CLOSED: Chat asks the dock
(`dock.peer.reachesClosed()`: the dock's answer about the asking app only) and where it is not, says "Chat is
reached only while it is open" at the top of the list ("Not now" puts it away until the page is loaded again) and,
for as long as it is so, in Chat's own Settings; when the person turns it on the notice goes by itself. "Open
Settings" is `dock.settings()`: the DOCK shows its own Settings panel over the app; asking changes nothing. A page
of its own (no dock) is asked by the browser alone and has no introducer: it says neither. (The notice's words
are now about ringing, below: "Chat does not ring while it is closed".)
A NEW DEVICE (found by the walk, fixed in the dock): the grant is the account's, kept in its files, and a device
that has just signed in has only the defaults until that file is read; a frame made by then lacked the microphone
until Chat's next opening (4 of 4 first openings on a device with no copy). THE DOCK NOW MAKES NO APP FRAME BEFORE
THE ACCOUNT'S SETTINGS WERE FIRST READ (Home `desk.ts frameGate`; whichever way the read settles; 5 s at most, so a
read that never settles keeps no app away). Measured here, navigation to the app's frame: 89 -> 186 ms on a device
that has a copy, 102 -> 295 ms on one that has none. The read must start at the supervisor's hello, as the store's
answer does, so that the two waits overlap.

**A call while Chat is closed and the dock is open: THE DOCK RINGS, with the person's grant** (the owner,
2026-12-13: "home should be able to ring for the chat app... if the user grants chat permission to ring"; a dock
feature any app can be granted: Home `ui/src/ring.ts`, common-lib `dock.ring`, DOCK-APPS.md). Until 2026-12-13
nothing rang: without "May reach you when closed" the offer was dropped at the dock; with it the dock woke Chat's
frame behind, the offer was handed to the page before the plugin had opened Chat and was REFUSED AND LOST, and a
sheet in a frame nobody sees would have rung for nobody anyway. AS BUILT:
- THE GRANT: "May ring you", Chat's row in the dock's Settings, off until the person turns it on; on also turns
  "May reach you when closed" on, and reach off turns ring off. Chat asks the dock what it may
  (`dock.ring.allowed()`, `dock.peer.reachesClosed()`), and where it may not ring says "Chat does not ring while it
  is closed" at the top of the list and in its Settings, with "Open Settings".
- ARRIVAL: nothing new on the wire, and the dock learns nothing of the call (the offer is sealed to Chat). The dock
  holds the blob and loads Chat's page behind. THE PAGE KEEPS WHAT ARRIVES BEFORE CHAT IS OPEN (`ui/src/peer.ts`:
  32 blobs, 120 s) and hands it to the plugin again when the plugin says Chat is open, and 400 ms later whether
  or not it says so. For that the plugin REFUSES what comes through the introducer before Chat is open
  (`engine::peer_in`: "Chat is not open on this device"; a knock apart, which needs no key) where it used to drop
  it in silence. The plugin verifies the offer under the caller's pinned key as for any call; only then is there a
  call line. And A PAGE'S START NO LONGER ENDS A CALL THAT ONLY RINGS (`calls::page_started`): a starting page
  ends the call that was on (its connections went with the page before), but a call that rings in has no
  connection, and the offer can now be taken before the page says it started; leaving it then declined the call
  by nobody's press (found by the walk: the second call to a closed Chat was "Declined" 19 ms after it rang).
- THE RING: for a call that rings in while the page is not shown (woken behind, or open behind another app) the
  page asks the dock (`ui/src/rtc/dock-ring.ts`): the call's id, the VERIFIED caller's account, voice or video. The
  dock's own bar says `@chat ("Chat"): @alice is calling.` with Accept, Decline and "Stop @chat ringing", and plays
  the dock's own sound where the browser lets the dock's page start one (the person has pressed in it at some
  time); the tab's title says who is calling either way. 45 s at most; one ring at a time in the dock; 6 in ten
  minutes for an app. Accept: the dock brings Chat to the front and Chat accepts the call it verified. Decline:
  Chat sends its Decline. The caller gave up, or another device answered: Chat tells the dock to stop. When the
  page comes to be shown, its own sheet is what rings and the dock's bar goes.
- AFTER THE REVIEW OF THE RING (psibase-ea, 2026-12-13; `~/agents/app/notes/dock-ring-api-review.md`):
  - ACCEPT IN THE DOCK ANSWERS WITH SOUND ONLY, also a call with video: Chat's own sheet lets the person choose
    "Audio only", the dock's bar has one Accept, and one press in the dock must not send the camera. The bar says
    so for a call with video; the camera is turned on by a press in Chat.
  - THE BAR, AND THE SWITCHES of Settings that came up at Chat's `dock.settings()`, take no press for 1.2 s: Chat
    chose the moment they came up.
  - The tab's title names the app first (`@chat: @alice is calling`), and the rows of the grants name it by its
    account first.
  - At most 3 rings in ten minutes for ONE caller inside the 6 for the app (the dock counts per app and caller). A
    ring the dock refuses as "busy" (it is ringing for something else) is asked again every 2 s while the call
    still rings.
  - A GRANT HOLDS ONLY FOR AN APP IN THE ACCOUNT'S DOCK NOW, checked where it is used (Home `grants()`): taken
    out, Chat rings no more, reaches nobody while closed, and a frame of it opened by address may not ask for the
    camera or microphone. TAKING IT OUT ALSO WITHDRAWS WHAT IT WAS ALLOWED: the dock writes the settings without
    Chat's entries then (a second transaction after the store's, only where Chat had something; 0.0579 PSI of
    fuel on the scratch chain) and says "Removing @chat also withdrew what you allowed it: ...". PUT BACK, CHAT
    STARTS WITH NO GRANTS, on a fresh device too (walked). THE LIMIT that is left: where that write did not go
    through, only a device that saw Chat taken out remembers it until the next Settings write.
  - An older copy of the settings file put back is refused by the shared reader (common-lib `settings.ts`,
    `older`), so a grant taken away does not come back with an old file; a device with no memory takes what is
    there.
  - "Stop @chat ringing" leaves "May reach you when closed" on, and the bar says so.
- EVERY DEVICE of the callee rings so, each through its own dock; one answering stops the others as before
  (`Taken`).
- NOT BUILT: no dock tab open at all (the browser closed, the phone locked): nothing rings; the caller's `Missed`
  mail makes the line "Missed call" the next time Chat opens. That needs the browser's notifications and push,
  which is a separate permission and a separate design.

## Hide message length (AS BUILT; schema version 4)

THE RULING (the owner's, for ChainMail and Chat alike): padding of what is kept on the chain is the SENDER'S
SETTING, because storage there costs. Chat agrees with ChainMail in the words of the setting, the frame and the
ladder; the format is in MESSAGE-SCHEMA.md §5 and `core/src/pad.rs`.

- **What is sealed is always a frame**: `u32 LE count | the packed Message | zeros`. NO COMPRESSION in Chat
  (ChainMail compresses first; a chat message is a sentence and gains nothing).
- **The setting, "Hide message length", default ON.** ON: every message that goes by the MAILBOX is filled up
  to its bucket (texts, receipts, reactions, a group's operations and picture, the missed-call line: all of
  them, so that a kind is not told by its length; a text of 1 and of 60 characters, a reaction and a receipt
  are the same bytes on the chain). OFF: what goes by the mailbox is sealed with no zeros.
- **Device to device is ALWAYS filled up**, whatever the setting: frames of a data channel, the copy sent to
  the account's other devices, introductions through the dock or the chain's signal, a call's signals.
  Introductions and a call's offer are filled up BEFORE they are cut into parts, so the introducer's 4096-byte
  blob and a signal's 1900 bytes hold as before (the parts carry a few hundred bytes more at most).
- **How the plugin keeps both rules** (`engine::seal_for`, `routed`, `unacked`): what a device keeps of its own
  message (the envelope table, which its other devices are sent) is always the filled-up sealing. With the
  setting off and no channel to the readers, the message is sealed TWICE, filled up and not, and the vault
  signs both in one call; the mailbox is handed the one with no zeros. A message that went over a channel and
  was not acknowledged FALLS BACK to the mailbox: with the setting off it is SEALED AGAIN with no zeros first
  (the device opens its own slot: one question to the vault, one signature); the receiver drops a second copy
  by the message's id. A row sealed with no zeros that can go direct after all is handed over as the device
  kept it. Where the vault does not answer at the fallback, the message goes as it is: longer, never less
  hidden.
- **Limits that moved.** A filled-up envelope is up to 255 bytes longer below 4 KiB and up to 1/16 longer above,
  so with the setting on the largest message the mailbox takes (16 KiB) is that much smaller than with it off;
  one that does not fit waits for a channel, as before. A message whose bucket would not fit an envelope at
  all (a frame above 248 KiB) is sealed as it is (it never goes by the chain).
- **Where the setting is kept**: on the device (the row `settings` of `Meta`), and as ONE FILE of Chat's folder
  in the account's Files, `@<account>/apps/chat/settings`, sealed with the store key the account's vault gives
  Chat (`app_secret("chat/store/1")`), so that every device of the passkey reads it and nobody else. Read at
  open; the newer of the device's and the file's holds; until either is read the default (on) holds. THIS IS
  CHAT'S FIRST WRITE TO FILES, by ChainMail's pattern (`client-plugin/src/files.rs`): the room is looked at
  before anything is written; a first grant is asked in steps of 8 MiB and is at least 16 MiB; every refusal is
  in Chat's own words with the kinds `files-full`, `files-declined`, `files-asked`. SAVING ASKS NOTHING: with no
  room in Files the setting holds on the device and `settings_note` says why; the question (Files' own) is put
  only when the person presses "Give Chat room in Files" (`files_room`).
- **The page**: Settings, from the top of the list (`ui/src/pages/settings.tsx`): the switch, what the choice in
  force does, and that device to device is always filled up. The label is ChainMail's. The explanation is
  Chat's own and shorter than ChainMail's, whose paragraph gives ChainMail's measured numbers and speaks of
  compression and attached files. The terminal view does not show the setting yet.
- **What it costs** (measured on the scratch chain, `e2e/sizes.mjs`): fuel is a straight line in the stored
  bytes, about 0.063 PSI + 0.0225 PSI per 100 bytes; a text of one character is 402 bytes stored with no zeros (0.1536 PSI) and 588 (0.1955 PSI)
  filled up.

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

## The account's history in its Files, at its host (DESIGNED, NOT BUILT; owner's ruling 2026-12-13)

THE GAP (found by the terminal walk, e2e/terminal.mjs). An account's devices are made equal only over a direct
channel between two of them that are open at the same time. A terminal can have no channel; a phone and a laptop
that are never open together are in the same place. Such a device has an EMPTY STORE: it shows no earlier
message, a conversation accepted elsewhere comes up as a request again, and mail taken from the chain's mailbox
by one device is never seen by the other.

THE RULING (owner): "Sealed history file in the person's Files, kept at their host … exactly this." So the
devices of an account ALSO meet in A SEALED STORE IN THE ACCOUNT'S FILES AT ITS HOST, folder `apps/chat/`, not in
mail to oneself: every device writes what it learns to that store and reads what the others wrote from it.
AND THE DEVICE-TO-DEVICE CATCH-UP STAYS, for everybody (owner: "we want to set people free from hosts which can
get shut down"): the store is an ADDITION; the direct channel remains a complete way to bring a device up to
date; an account loses nothing if its host disappears (below). NOT BUILT: it stands on the hosts' shared store (x-files and its client, branch claude/hosts),
which reaches this branch with that merge.

WHAT THE HOST'S STORE GIVES (x-files, XFILES.md): for (account, app) at a host, BLOCKS (opaque bytes of at most
1 MiB, named by content id, read only by the account) and ONE ROOT (the account's signed statement of its tree,
with `sequence` = the last plus one and `previous` = the hash of the last, counter-signed by the host). The root
is the only thing that changes, and it changes by compare-and-swap. The design uses exactly these two.

### What is stored

Everything a device needs to be the same as another, and nothing a device can make again:

1. ENVELOPES: every message of every conversation, in both directions, as the ORIGINAL signed, sealed envelope
   (what the mailbox or a channel carried; a device opens it with the account's roots as it opened it the first
   time), with what the envelope does not say: which carrier it came by and, for mail, its id in the chain's
   mailbox. Group logs and pictures are envelopes too. Attachments and pictures above 64 KiB are blocks of their
   own, named from the envelope's record.
2. STATE: the entries of the one map the devices already reconcile by (`chat-core::state`): accepted and
   declined (blocked) requests, when each message was read (`seen/`), the ticks under one's own messages (`got/`,
   `readby/`), reactions, the place of a line (`at/`), deleted-for-me, acknowledged safety changes, what became
   of a call, and the setting file's twin is not here (settings are their own file, as built). Each entry with
   its own rule (the earliest holds, the latest holds), so the order in which entries are read never matters.
3. MAILBOX ITEMS TAKEN: for each mail id of the chain's mailbox, that its envelope is in the store (1 says so).

NOT stored: DRAFTS (ruled: "drafts synced between devices (when online at the same time)": they stay in the
state the direct channel carries between devices that are open together, as today, and are not written to the
host), the outbox (`sending`, `waiting`, `failed` are a device's own), keys of any kind,
the direct channels' hellos, typing, presence.

### Layout: a log for each device, a snapshot, one manifest

- A LOG FOR EACH DEVICE. A device appends records (an envelope, a state entry) to ITS OWN log and to no other.
  A log is a list of SEGMENTS: a segment is one block of records in the order the device learned them; the last
  one is OPEN (written again as it grows, under a new content id), and it is CLOSED at 256 KiB of records or
  when it is a day old. Closed segments never change.
- A SNAPSHOT, from time to time (when the logs since the last one pass 4 MiB, or 64 segments): the whole state
  map and the list of conversations with their newest lines, and for every log how far the snapshot has read
  it. Any device may write one. It is what a new device reads FIRST.
- ONE MANIFEST, the tree the root names: `{ version, logs: [{ device, closed: [segment ids], open: id or none,
  records: count }], snapshot: { id, read: [{ device, records }] } or none }` (pssz, one sealed block). The
  device ids are the plugin's own (`wire`'s device id, random on a device's first start).
- Every block is pssz, then padded, then sealed (below). Nothing is packed by hand.

WHY LOGS FOR EACH DEVICE AND NOT ONE FILE: two devices then never write the same block. The only thing they
both change is the manifest, and merging two manifests is a UNION: each log's list of closed segments only ever
grows, an open segment is its device's alone, and of two snapshots the one that has read more holds. And because
the records are the envelopes (the same envelope twice is one, by its id) and state entries (commutative,
idempotent), reading the logs in any order gives the same store.

### Two devices writing at once, without loss

A device that has something to write: puts its blocks (new or regrown open segment), then asks the host to move
the root from the one it read (`previous`, `sequence + 1`) to a manifest that is THE UNION of the one it read and
its own change. If another device moved the root meanwhile the host refuses (the sequence is taken); the device
reads the new manifest, unites again (its own log is untouched by anybody else) and asks again. Nothing of
either is lost: no device ever writes into another's log, and a manifest that drops a segment the previous one
had is not written by this code and is REFUSED BY A READER (a device remembers the highest sequence and every
segment id it has seen for each log; a root that goes back, or a log that lost a closed segment, is not taken,
and the screen says the host answered with an older copy).
What a host could still do: hand a NEW device an old root that the account did sign (a new device has no
memory to compare with). It then lacks the newest lines until another device writes again; it never has wrong
ones. Stated, not solved.

### Mail is deleted from the chain only after it is in the store

Today a device takes mail from the chain's mailbox and acknowledges it (`chat.ack`), which lets the chain
delete it; the other device never sees it. WITH A STORE: a device acknowledges a mail id ONLY AFTER the host
has counter-signed a root (`RootAck`) whose manifest contains the segment that holds that envelope. Until then
the mail stays on the chain and any device may read it again (taking it twice is harmless: one id). So the
order is: read mail, append, put blocks, move the root, THEN `chat.ack`. A device with no host acknowledges as
today.

### How a terminal and a fresh browser load

Open: the plugin has the store key and the own-device key from the vault (the account's roots; nothing to set
up). It verifies the host (x-files' two-way check), reads the root (both signatures), the manifest, the
snapshot: the list of conversations with their newest lines is on the screen after THREE requests. Then the
segments written after the snapshot, newest first; older segments are read when a conversation is scrolled
back into them. What is read is kept in the device's own tables as today (sealed with the store key): the
device's tables are a copy of the store, and a device that is not new reads only what changed (the manifest
says which logs grew). A device subscribes to nothing: it reads the root again when it is opened, when the
page comes to the front, after it writes, and while open every 30 s (one small request answered "not changed").

### The direct channel stays, whole (ruled)

Two devices that are open together keep their channel and EVERYTHING it does today: the catch-up (`sync` /
`fetch`, the pull by ids, space by space) and the live push of every envelope and state entry, drafts among
them. It is a complete way to bring a device up to date and it needs no host. With a store there are then two
things that make devices equal, and they cannot disagree, because both carry THE SAME RECORDS (the original
envelopes, the state entries with their own rules) into the same device tables: whatever a device learns, from
the channel, the mailbox or the store, it keeps and appends to its own log. A record that came both ways is one.

IF THE HOST DISAPPEARS (shut down, or the person leaves it): nothing is lost. Every device still holds its own
copy (its tables), devices that are open together still catch each other up directly, and mail is acknowledged
as for a person with no host. When the person chooses another host, the first device that opens WRITES THE
STORE AGAIN FROM ITS OWN COPY (its envelopes and state as a new log and a snapshot), and the others unite with
it as with any manifest. What a device that was never open together with another had not yet received from the
old host's store is what it lacks, and the screen says the old host could not be read.

### A person with no host

Nothing changes from today (the channel's catch-up is theirs as it is everybody's), and it is said plainly,
once, where the person would look (Chat's Settings, and the terminal's gate): "Your conversations are kept on this device. To have them on all your devices, choose a host
for your files." with the way to Files. Devices that are open together still make each other equal over the
channel. A terminal shows what arrives from then on.

### Sealing, and hiding lengths

- KEY: the OWN-DEVICE KEY, `app_secret("chat/own/1")` of the vault (KEYS-DESIGN.md 4.1; defined, and until now
  asked for by nothing): the same on every device of the passkey, another for another passkey, account or
  network; no random root and no key table. From it, for each block, HKDF-SHA-256 with the block's place
  (`log | device | index`, `snapshot | sequence`, `manifest | sequence`) as info; AES-256-GCM, random nonce, the
  place as AAD, so that a host cannot pass one block off as another or an old open segment as the new one.
- LENGTHS: every block is framed and padded exactly as a message is (`u32 count | bytes | zeros`, the ladder of
  "Hide message length": a multiple of 256 up to 4 KiB, then 1/16 of the power of two), ALWAYS, whatever the
  person's setting for the chain (the setting is about the chain's price; a host's room is the person's own
  allowance). A CLOSED segment is filled to exactly 256 KiB. What the host learns: that the account uses Chat,
  how many blocks, their bucket sizes, when each device writes, and the account's address; never who it talks
  to, how many conversations, or a word.
- The host cannot read, change or forge a block (AEAD), nor reorder a log (the index is in the key and AAD).

### Room: asking before writing (Mail's pattern)

As Mail does (its `client-plugin/src/files.rs`): the room is looked at BEFORE a write, nobody pays for a write
that is refused, and no raw refusal is shown. A first grant is asked in steps of 8 MiB, at least 16 MiB (the
question is Files' own). Where the grant is too small Chat says how much more it needs and sends the person to
Files with one press; the typed failure is `files-full`, the same name as Mail's. Until there is room the
device goes on as "a person with no host" does (and acknowledges mail as today, or the mailbox would fill): the
notice says the other devices are not getting what this one writes.

### What it costs

- ON THE CHAIN: NOTHING NEW. No transaction is added; the one existing transaction that moves is `chat.ack`
  (later, after the host's counter-signature). Fuel per message is as measured (e2e/sizes.mjs).
- AT THE HOST (the person's allowance there): a text is its envelope, about 400 bytes (660 with its length
  hidden), plus a few state entries of about 60 bytes: about 1 KiB a message with everything. 10,000 messages:
  about 10 MiB in about 40 closed segments. Pictures as they are (sealed, in blocks). A snapshot for 200
  conversations: under 256 KiB.
- REQUESTS: a write is 2 requests (the open segment's block, the root), made at most once in 2 s while things
  happen and at once before an acknowledgement; a quiet device makes one small read in 30 s. A new device:
  3 requests to the first screen, then one per segment it reads.
- THE VAULT: one signature per root (`app_sign`, no question to the person), one `app_secret` at open.

### What Chat needs of the hosts' store library (it builds none of this itself)

The store library (the Hosts work: x-files' client crates and `@psibase/host-stores`) today has resumable and
ranged reads of files; it is getting an append API, merge on concurrent writers and a Rust store. Chat's logic is
its client plugin (Rust, the same wasm in the browser and under clpsi), so CHAT USES THE RUST STORE EVERYWHERE and
the TypeScript one nowhere. What this design asks of it:

1. A SESSION FOR THE APP `chat` opened by the plugin with no page asking (`host_hello` / `host_open`), for the
   person's first listed host, with the two-way verification done by the library.
2. NAMED LOGS, append only: `append(log, record bytes)` where the log's name is the device's id; the library keeps
   the open segment (regrown under a new content id), closes it at a size the app gives (256 KiB) or an age, and
   never changes a closed one. Segments as independent sealed blocks.
3. SEALING BY THE APP'S KEY AND PLACE: either the app hands over bytes it sealed itself, or the library seals
   with a key and associated data the app supplies for each block (Chat's own-device key and the block's place);
   the library must not need a key of its own for Chat's blocks. Padding: left to the app, or the same ladder as
   "Hide message length" with a closed segment filled to its size.
4. THE ROOT MOVED BY MERGE AND RETRY on a stale sequence, the merge being a union of each log's segment list
   (and, for the app's one extra entry, the snapshot: an app-supplied "which of two holds").
5. THE HOST'S COUNTER-SIGNATURE HANDED BACK to the caller for the root that contains a given append (Chat
   acknowledges mail on the chain only after it): "this record is in a root the host signed", as an answer.
6. READING: the manifest; a log's segments from a given record count on, newest first; one block whole or a
   range of it; and a cheap "has the root moved since sequence N" for the 30 s look.
7. MEMORY AGAINST GOING BACK: the highest sequence and the segment ids seen per log, kept by the library in the
   device's own tables, and a typed refusal when a host answers with less.
8. DELETING BLOCKS no manifest names any more (after a segment is rewritten or a snapshot replaces another),
   with the room given back.
9. ROOM: what is used and granted, asked BEFORE a write, and a typed "full" (Chat shows it as `files-full`, in
   Mail's words).
10. FROM A PLUGIN: requests to a host outside the network's domain go by whatever way the platform rules (Home's
    approval path in the dock; clpsi's `outside` list in a terminal): the library hides which.

### Deleting: as soon as practical (ruled)

Delete-for-me, delete-for-everyone and a self-deleting message whose time has come are state AT ONCE on the
device and, through the store and the channel, on the others. THE ENVELOPE ITSELF LEAVES THE STORE PROMPTLY, and
never waits for a snapshot:
- in the device's own OPEN segment: with the very next write (the open segment is written again without it; the
  old block is deleted at the host);
- in one of its own CLOSED segments: that segment is written again without the envelope and the manifest moved
  to the new block, the old block deleted, WITHIN 60 SECONDS of the deletion while the device is open (several
  deletions in that time are one rewrite of a segment, at most 256 KiB);
- in ANOTHER DEVICE'S log (a message both devices received): only that device rewrites its own log; it does so
  within 60 seconds of learning the deletion (from the channel at once, from the store at its next look, at most
  30 s later), or when it is next opened. Until then the envelope is still in that device's sealed segment at
  the host, readable by nobody but the account's devices. Stated: a device that is never opened again keeps its
  segment; another device of the account may then rewrite an abandoned log (one not written for 30 days).
- a snapshot never holds a deleted line's text: it is written again with the rewrite.
A host that keeps a block it was told to delete holds sealed bytes it cannot read.

### Decided, and still open

- RULED: the device-to-device catch-up stays for everyone; drafts travel between devices open together; deleting
  is as soon as practical (above).
- RULED: A CHANGE OF PASSKEY IS NOT SUPPORTED NOW: nothing is designed for it.
- NOT ANSWERED, kept as designed: with several hosts in the person's list the store is at the FIRST only; a
  device with years of history loads the snapshot and the newest segments first, older ones when scrolled into.

## When the hosts' inbox and outbox land: what moves, and what Chat asks of Home (A PROPOSAL; nothing is built)

For the Hosts builder and psibase-ea to read. The design is `packages/local/XFiles/XFILES.md`, "Inbox and outbox",
on `claude/hosts`, as amended by the owner's ruling of 2026-12-13: ONE ENTRY FOR AN ACCOUNT, NOT FOR AN ACCOUNT AND
APP ("whoever is coordinating the account organizes all apps under one IPFS root. so this should be a feature
coordinated by Home as part of message passing. Home fetches the IPFS root, then takes the folder for the app in
question and returns just the sub folder"). So Chat never posts an offer, never sees the root, and reaches no
host for this: it asks Home through the dock. Chat builds nothing of it until the design is amended and the
coordinator says so.

### What moves

- `chat::send`, `chat::ack` and `chat::sweep`, with the mailbox's tables (the body row, the inbox row for each
  recipient) and the `inbox` query, RETIRE WHOLE. No second path is kept (no legacy fallbacks): the `Carrier`
  that is the chain's mailbox is replaced by one that asks Home. What the plugin seals is unchanged: the same
  `Sealed` envelope, one slot for each member and the sender's own, padded as today.
- `chat::signal` STAYS (a live event that is kept nowhere: introductions where there is no introducer). THE ROOMS
  STAY as they are.
- THE ORDER STAYS: direct first. A message goes over a verified channel where every recipient has one, and then
  nothing is put anywhere and no host learns of it. The outbox and inbox are the fallback: after 10 s with no
  `ack` on the channel (`ACK_MS`), when the channel closes, or when there is no channel.
- ARRIVAL IS HOME'S NOTICE, not the chain's event: "your sub-folder from @x changed". Chat fetches (through Home),
  verifies each envelope as it verifies mail today (signature under the pinned key, slot, conversation,
  membership, replay), stores, and then acks.
- THE 16 KiB CAP OF THE MAILBOX GOES. A whole `Sealed` up to the 256 KiB a channel carries can wait for somebody
  who is away: "Above 14 KB a message is delivered when the other side is online" is no longer true and the words
  go with it.
- A GROUP MESSAGE IS STORED ONCE, with the members as its guests (the cap of a group is 32, under the 64 readers
  of a permission): one put, and Home offers it to each member.
- A STRANGER'S FIRST MESSAGE: ONE QUESTION, ASKED BY HOME ("@x has sent you something kept at <host>. Fetch
  it?"). Chat's request row then shows what was fetched, as today; Chat asks no second question before it. Home
  must tell Chat nothing of an offer the person has not let it fetch.
- KEYS: unchanged. The account's keys in Chat are its app keys, and the row of an account's key is looked up by
  `key_of` (being built on `claude/app-keys`): Chat takes its answer and carries no key ask of its own in its
  messages. An account `key_of` has nothing for is held on the device ("Waiting for @name to sign in") as today.
- DELETING FOR EVERYBODY takes the item out of the outbox as well, where it still waits there.
- THE TERMINAL VIEW sends and fetches the same way once the hosts' transport runs under clpsi; until then it
  reads what a browser of the account stored. (Not settled: see the open points.)

### The dock call shape Chat would want of Home (`dock.mail`, beside `dock.peer`): THE FIRST PROPOSAL, WITHDRAWN

(Kept for the comparison below. The one shape Chat would accept is the Hosts builder's `dock.pass` with seven
changes: "One API", after the open points.)

The app is the frame's, never the message's, as for `dock.peer`. Every call is for the signed-in account. Bytes
are opaque to Home: Chat's sealed envelopes, already padded.

```ts
interface Mail {
    /** Whether this account can keep an outbox at all (it has a host that takes one), and what a send may be. */
    can(): Promise<{ send: boolean; maxBytes: number; maxGuests: number }>;

    /**
     * PUT `bytes` IN MY SUB-FOLDER FOR EACH OF `to`, stored once, and offer it to each. `id` is the app's own id
     * of the item (Chat: the message id, 16 bytes hex): putting the same id again is the same item, not a second.
     * Resolves when the item is kept at the sender's host AND each receiver's host took the offer, or says for
     * which accounts it did not and why. Nothing is retried in silence: Chat keeps its outbox row until this
     * resolves and shows "waiting".
     */
    put(item: { id: string; to: string[]; bytes: Uint8Array; expiresMs?: number }): Promise<{ account: string; offered: boolean; why?: "no-host" | "inbox-full" | "no-keys" | "unreachable" | "last-resort-declined" }[]>;

    /** Take an item of mine out of my outbox (deleted for everybody, or every guest has acked it). */
    drop(ids: string[]): Promise<void>;

    /**
     * WHAT WAITS FOR ME IN THIS APP, from each sender: the items of my sub-folder of their folder that I have not
     * acked. Home has fetched and checked the offer and the folder; Chat is handed only the items of ITS app.
     * `from` is the account whose signed offer named the folder (the host's word is not taken for it).
     */
    waiting(): Promise<{ from: string; items: { id: string; bytes: Uint8Array }[] }[]>;

    /** Told when `waiting()` would say something new for this app ("your sub-folder from @x changed"). */
    onChanged(handler: (from: string) => void): () => void;

    /**
     * I HAVE THESE, in my own store: Home may clear my inbox entry for `from` when every app's part of it is
     * acked, and tells `from` (the ack that rides an offer back, or over the channel where there is one).
     */
    ack(from: string, ids: string[]): Promise<void>;

    /** Told when a receiver has acked items I put: Chat ticks "delivered" and may `drop` when all guests have. */
    onAcked(handler: (acked: { by: string; ids: string[] }) => void): () => void;
}
```

Why this shape, point by point:

- ITEMS HAVE THE APP'S OWN IDS, and the ack names ids, not "everything up to a sequence": the sequence is the
  account's (one entry for an account, all apps), so no app can know what a number covers; and Chat's receipts
  are for a message. Home maps ids to whatever it counts.
- SEVERAL DEVICES OF THE SENDER write the same outbox: two of them putting at once must both keep their item
  (merge and retry at Home, as the store's root does). Chat cannot coordinate them: its own-device store is not
  built.
- `put` SAYS WHY for each account: Chat must tell the person the truth about a line ("waiting for @x to sign
  in", "@x has no host you can write to").
- THE LAST RESORT (an offer row on the chain, recorded for good) is asked of the person by Home, once for a
  receiver, in Home's words; `last-resort-declined` is what Chat is told if they say no. Chat sends no transaction
  for a message any more.
- `ack` ONLY AFTER THE ITEM IS IN CHAT'S OWN STORE at the account's host, where its other devices read it (the
  rule Chat already has for the chain's mailbox once it has a store). Until Chat has that store the first device
  to ack takes the item from the others, as today.
- WHAT WAKES A CLOSED CHAT: nothing new is asked. Home's notice is for an open page. Where the person let Chat
  reach them while closed, Home may load Chat's page behind for a change in its sub-folder as it does for a blob
  the introducer held; that is the same grant and the same hold.
- WHAT AN OPEN CHAT IS TOLD AND HOW SOON is Home's to say: a look when the dock opens and then at Home's own pace,
  and at once when the sender's dock says "look now" through the introducer (the receiver is here). Chat does no
  timer of its own for it.

### Open points (for the amended design; none is Chat's to decide)

1. A SENDER WITH NO HOST has no outbox, and the last resort carries only a root. Chat works without a host
   today (the chain's mailbox). After the move such a sender can write only to somebody who is online. Is that
   accepted, or does the last resort carry a small body?
2. THE RATE: 60 offers an hour to one receiver is one a minute. Every message, receipt, reaction and group
   change of Chat is an item. With one entry for an account all apps share it. Home would have to gather items
   for a moment before it offers, and the figure should allow a burst.
3. ACKS AND THE CAP ON DIFFERENT RECEIVERS (50 a day at a host): an ack is an offer back to the sender. A person
   who fetched from more than 50 senders at one host in a day could not ack them. Acks to somebody who holds an
   entry for you should not count.
4. THE READ RECEIPT AND "DELIVERED": today both hosts learn who writes to whom; with ids in the ack they also
   learn how many. Acceptable, as for the chain today (which shows it to everybody), but it should be said.
5. THE TERMINAL VIEW has no dock. Either Home's part is a library the terminal also runs, or the terminal reads
   and writes only through a browser of the account.

### One API: `dock.mail` (above) against `dock.pass` (XFILES.md 3A), and the one shape Chat would accept

Read at `claude/hosts` 51a79a35c1, "Inbox and outbox" and its 3A, as the model stands now: every account has an
inbox and an outbox on the chain besides those at its hosts; one entry for a pair of accounts; the coordinator
(Home in the dock, clpsi in a terminal) builds the root, posts, fetches, clears and acks, and hands an app only
its own sub-folder. Nothing of it is built, here or there.

| | `dock.mail` (Chat's first) | `dock.pass` (3A) | Which, and why |
|---|---|---|---|
| What an app hands over | items with the app's own ids; Home keeps the list for a receiver | sealed files (`put`), and THE APP'S OWN SUB-FOLDER BLOCK that lists them (`offer(to, folder, files, replaces)`) | 3A. The coordinator cannot open a sub-folder and should not have to: the list is the app's, and no item id of an app is told to Home |
| The name of a thing | the app's id (a message id) | a content id; the handle of an offer is the content id of the app's own block | 3A. Both are the app's own; Chat keeps message id to content id in its store |
| The pair's sequence | hidden behind ids | never shown ("Never the pair's sequence") | the same |
| Two devices of the sender at once | Home must merge | each device's block stands (`mine(to)` gives more than one) until a device folds them | 3A. No loss without anybody coordinating; Chat's rule is below |
| The ack | `ack(from, ids)` after the item is in Chat's store | `done(from, folder)`: "I have what I need of that sub-folder in my own store" | 3A: for a sub-folder, after the durable store. As asked |
| What the sender learns | `onAcked(ids)` | `sent`: posted, received, declined, never-fetched, refused, for a handle | 3A, with "received" made exact (change 3) |
| A stranger | one question, Home's | one question, Home's, asked at the first `offer`; `waiting()` says `accepted: "contact" or "just-now"` | the same; 3A's is more complete |
| A sender with no host | open point 1 | pins in the chain's Files, 64 KiB a file | 3A answers it |
| The rate | open point 2 | the coordinator gathers for 2 seconds before it posts | 3A answers it |
| What it may hold, asked before | `can()` | only by failing (`too-large`) | `dock.mail`: change 2 |
| The name | `mail` | `pass` | `pass`: it passes any sealed files between accounts, not letters only |

THE ONE SHAPE CHAT WOULD ACCEPT IS `dock.pass` AS 3A HAS IT, WITH THESE SEVEN CHANGES:

1. LISTENERS ARE NAMED AND STOPPED AS THE DOCK'S OTHERS ARE (`dock.peer.onMessage`): `onSent(listener)` and
   `onChanged(listener)`, each returning the function that stops it. The rest keeps 3A's names: `put`, `mine`,
   `offer`, `waiting`, `read`, `done`.
2. `limits() -> { fileBytes, guests, pinsOnChain }`: what a `put` may be NOW for this account (1 MiB at a host, 64
   KiB where the person pins in the chain's Files). Chat must say "this is delivered when @x is online" before
   the person sends, not after a `too-large`.
3. "RECEIVED" MEANS DURABLE AT THE RECEIVER: the sub-folder and its files are in the receiver's coordinator's
   store AT A HOST OF THEIRS (or on the chain), or the receiver's app said `done`. Not "in the memory of a
   device". It is what lets the sender offer a line without those files, so it must survive the loss of the
   device that fetched.
4. `waiting()` AND `read` ANSWER THE SAME ON EVERY DEVICE OF THE RECEIVER UNTIL `done`: a sub-folder is handed to
   the app on each device that asks until one of them says `done`. (After that the others learn it only from the
   app's own store. Chat's own-device store is not built: until it is, the device that says `done` is the one
   that has the messages, as with the chain's `ack` today.)
5. THE SUB-FOLDER BLOCK IS THE APP'S BYTES, SEALED OR NOT AS THE APP CHOOSES. It is fetched under the sender's
   signed offer by its content id, so it is the sender's whatever it holds. Chat's would be a plain list (message
   id, content id): each file is already sealed with a slot for each member, and a second sealing of the list
   for each of up to 31 members is a question to the vault each for nothing the sender's host does not see
   in the permission's list of files and guests.
6. A CLOSED APP: where the person let the app reach them while closed ("May reach you when closed"), a change of
   its sub-folder is held and its page loaded behind, as for a blob the introducer held; without it `onChanged`
   is for an open page and `waiting()` says it at the next opening. The same grant, read through the dock's list
   as every grant is.
7. `replaces`, THE RULE FOR AN APP WITH SEVERAL DEVICES, said in 3A as the app's duty: a device names in
   `replaces` only a block IT made, or one whose every file `onSent` has said is received. Chat would keep to
   that; with it two devices never lose each other's line, and the blocks of a device that is gone go when their
   files are received or at their expiry.

WHAT CHAT WOULD DO WITH IT (nothing is built): a message that falls back from the channel is `put` once for all
its recipients; for each recipient the device's block for them is offered again with the file added
(`replaces`: its own last block); `onSent` "received" ticks the line delivered and lets the next block leave the
file out; "declined" and "never-fetched" make the line `failed` with those words; `asked` shows "waiting for
your answer" on the line. Arriving: `onChanged` (or `waiting()` at opening), `read` each file not yet in the
store, verify as mail is verified today, store, `done`. Deleting for everybody: an `offer` whose block leaves
the file out.

OF THE OPEN POINTS ABOVE: 1 and 2 are answered by 3A (the chain's Files; the 2 seconds). 3 (acks against the cap
on different receivers) and 4 (what the hosts learn from acks) are the coordinator's now and should be said in
XFILES.md 5 and 6. 5 is answered: clpsi is the coordinator in a terminal.

## Who is who

Names and avatars come from Profiles; "who do I know" from Contacts. A first message from an account that is
neither a contact nor already accepted lands in Requests: sender name and text only, attachments not shown or
decoded, until accepted (a last-writer-wins entry, so every device agrees).

## The client plugin's API (what both views use; JSON at the page, bytes as hex)

The plugin is the brain; a view owns only what its host alone has. All lists are connections (`Page` in). This
section is the interface as built (`client-plugin/api/src/lib.rs`, crate `chat-client-api`; interface `chat`,
events `chat.events`). Only the app's own view is answered (but `card`, for the landing page). An id (`conv`,
a message's `id`, `device`) is 16 bytes as 32 lowercase hex digits. Until Chat is open (`open`) every method but
`status`, `open` and `knocks` fails with "not open: ...".

Keys
- `status() -> { user, keys, key_version, device, introducer: "provider"|"chain"|"none", pending }`.
  `keys`: `""` (not opened yet), `"ready"`, or what stands in the way: `"pending"` (the account's key roots are
  not on the chain yet: the platform publishes them a moment after sign-in), `"locked"` (the vault is locked on
  this device), `"other-passkey"` (this device's vault is of another passkey than the roots), `"apart"` (the
  browser keeps the vault's storage apart from this page). `key_version`: the version of the roots Chat is open
  under (0: not open). `pending`: how many pieces of work wait for a transaction (see `sync`).
- `open() -> status`: opens Chat for the signed-in account, asking the user nothing and making no transaction:
  reads the account's roots, asks the vault for the store key (`app_secret("chat/store/1")`), opens this device's
  store, reads the whole inbox (pages of 50, one vault call a page) and subscribes. A vault that refuses later
  closes Chat again (memory dropped, with the store key) and `status().keys` says why.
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
Settings ("Hide message length" above)
- `settings() -> Settings { hide_length }`; `set_settings(settings)` (on this device at once, then the sealed file in the account's Files; asks nothing); `settings_note() -> String` ("": in Files; else why not); `space() -> Space { granted, quota, used }`; `files_room() -> Space` (the person's press: Files asks for a first grant, then the file is written; fails with `files-asked: …`, `files-declined: …`, `files-full: …`)

Calls (media is the page's; who may ring whom, state and verification are the plugin's). AS BUILT ("Calls, AS BUILT" above).
- `call_start(conv, video) -> call` (in a group where a call is on: joins it); `call_accept(call, video)`; `call_decline(call)`; `call_hangup(call)`; `calls() -> [CallInfo]`
- from the page: `call_local(call, leg, sdp)` (the offer or answer it made for a leg, ICE gathered); `call_connected(call, leg, fp_local, fp_remote)` (the leg's connection stands: the fingerprints of the descriptions in use); `call_lost(call, leg)`; `call_media(call, audio, video)` (what this device sends now)
- events: `call { info: CallInfo }` where `CallInfo { call, conv, group, from, outgoing, video, state: "ringing-out"|"ringing-in"|"connecting"|"active"|"ended", reason: ""|"declined"|"busy"|"no-answer"|"missed"|"cancelled"|"answered-elsewhere"|"declined-elsewhere"|"unverified"|"failed"|"over"|"unreachable", verified, at_ms, active_ms, audio, camera, peers: [{ account, device, leg, state: "ringing"|"connecting"|"active", verified, audio, video }] }`; `call_offer { call, leg, account }` (make a leg and its offer); `call_answer { call, leg, account, sdp }` (take this offer, answer); `call_accept { call, leg, sdp }` (take this answer); `call_close { call, leg }`
- `ConvInfo.call_on` (a group call is on that this device is not in); `MessageLine.kind == "call"` with `note`: "answered"|"missed"|"declined"|"no-answer"|"cancelled"|"busy" and `text`: "video"|"voice", a space, the seconds talked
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
nonces, salts, the device id and the 64 bytes each `seal` takes come from it (`rand.rs`). The plugin holds no private key: only the store key, in memory.

Tables (persistent, on the device; `store.rs`). `Device` is plain: user -> this device's 16-byte id. Everything else is sealed: `Pin` (pinned keys, every version seen), `Conv` (a conversation's
line and counters), `Ops` (a group's signed log), `Chunk` (messages, 32 to a chunk), `Loc` (message id -> its
place), `Env` (the sealed envelope of every message taken, by sender and id: the replay set, and what own-device
reconciliation will serve), `Attach` (attachment bytes), `Pic` (a group's picture bytes, by group and SHA-256; only bytes a signed operation of the group's log names), `State` (the last-writer-wins map: `accept/`, `block/`,
`draft/`, `seen/`, `safety/`, `del/`), `Held` (envelopes waiting for a group's operations, at most 64), `Outbox`
(what is `sending`, `waiting` or `failed`, and what is held unsealed for a recipient that has published no key roots yet), `Meta` (receipts owed). A sealed row's key is the first 16 bytes of
SHA-256("psibase chat/1/rowkey" | store key | table | 0 | the row's own key), so the host sees neither accounts
nor conversation ids, and its value is `store::seal_row` (AES-256-GCM, a random nonce, AAD = table | key). Under
another passkey's store key the rows are not found at all.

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
`engine::place_from(keyring, bytes, carrier, source)` (the same pipeline; `source` is the mailbox, a peer's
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
   "may reach me when closed" (as first designed: default on for Chat calls; SUPERSEDED: no app is on by default, see "Nothing is allowed until the person allows it"). (e) The service-side scoping tests still apply, with the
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
