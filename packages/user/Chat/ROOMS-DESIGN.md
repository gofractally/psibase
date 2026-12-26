# Chat rooms: design (written before the build; nothing in this file is built unless section 12 says so)

Owner's ruling: "groups need the feature set of Telegram chat groups (admins, moderators, ban lists)". This is the
design for ROOMS. The small sealed groups of DESIGN.md (at most 32 members, a signed operation log inside the
encryption, one admin whose one extra power is removing people) stay exactly as built. A room is the large kind:
its government is on chain, its lines never are.

Words used: the **owner** of a room (one account, can hand the room over), an **admin** (an account with a set of
rights), a **moderator** (an admin with the preset of rights below; not a separate kind of row), a **member**.

## 1. What is on chain and what is not

| On chain (the `chat` service; pssz rows, pql queries) | Never on chain |
|---|---|
| the room, its owner, its settings | any chat line, reaction, edit, deletion, pin, topic |
| admins, each with rights and a title | a private room's member list (working default, see 11.3) |
| bans, mutes | a private room's key |
| invite links (a public key, never the secret) | an invite link's secret |
| join requests while they wait | read state, typing, presence |
| a public room's member list | |
| the admin log | |

Every action below is an admin action or a person's own join/leave. A room with ten thousand talking members and no
admin activity writes nothing.

## 2. Rows

Limits are constants in `chat-wire::limits`; the numbers here are the proposal.

```
Room      { name: String (slug, 3..32, the key), title: String ≤64, description: String ≤160,
            picture: Vec<u8> (Files content id or empty), accent: u16,
            owner: AccountNumber, private: bool, announce: bool, slow: u32 (seconds, 0 = off, ≤ 3600), timer: u32, keep, newcomer (sections 13, 14),
            requests: bool, defaults: u32 (member permission bits), epoch: u32 (private: the key's number),
            created: u32, members: u32 (public rooms; 0 for private), admins: u16, bans: u32, log_next: u64,
            log_first: u64, keeper: Option<AccountNumber> }
Admin     { room, account, rights: u32, title: String ≤32, by: AccountNumber, at: u32 }        key (room, account)
Member    { room, account, at: u32 }                 key (room, account); second key (account, room). PUBLIC rooms only
Ban       { room, account, by, reason: String ≤160, until: Option<u32>, at: u32 }                key (room, account)
Mute      { room, account, by, until: u32, at: u32 }                                             key (room, account)
Link      { room, id: Vec<u8> (33: a compressed secp256k1 public key), by, label: String ≤32,
            expires: Option<u32>, limit: Option<u32>, used: u32, revoked: bool, at: u32 }        key (room, id)
Request   { room, account, link: Vec<u8> (the link used, or empty), at: u32 }  key (room, account); second (account, room)
LogEntry  { room, seq: u64, at: u32, actor: AccountNumber, kind: u8, subject: Option<AccountNumber>,
            detail: String ≤200 }                                                               key (room, seq)
Featured  { fewer, older, name }                     as today: the order of the landing page, public rooms only
```

Rights of an admin (bits of `rights`):

| bit | right | lets the holder |
|---|---|---|
| 1 | INFO | change title, description, picture, accent, slow mode, announcement mode, member defaults |
| 2 | DELETE | delete anyone's line, delete all lines of an account (both are signed lines, section 6) |
| 4 | BAN | ban, unban, mute, unmute |
| 8 | INVITE | make and revoke links, approve and deny requests, turn requests on or off |
| 16 | PIN | pin and unpin |
| 32 | TOPICS | open, rename, close topics |
| 64 | ADMINS | name and remove admins, within the rule below |

**Moderator** = the preset `DELETE | BAN | INVITE` (delete, mute, ban, approve). The screens offer "Moderator" and
"Admin (choose rights)"; the chain keeps only the bits.

The **owner** holds every right, always, and has no `Admin` row. Only the owner hands the room over, makes it private
or public, or closes it.

Rule for ADMINS (Telegram's, stated exactly): a holder of ADMINS may give another account only rights it holds
itself, may change or remove only an admin all of whose rights it also holds, and never changes its own row except
to give it up. So a moderator (no ADMINS) cannot name anyone, and an admin cannot make someone stronger than itself.

Member permissions (bits of `Room.defaults`; what a member who is not an admin may do):

| bit | permission |
|---|---|
| 1 | send text |
| 2 | send media and links |
| 4 | add members (public room: nothing to do, anyone joins; private room: may pass the key on, section 7) |
| 8 | pin |

Default for a new room: text and media. Announcement mode is the same as clearing bit 1 and 2 for members, kept as
its own flag because that is how people think of it and so that turning it off restores what was there.

Not in this design: per-member exceptions to the defaults (Telegram's "restrict this member"). A mute is the one
per-member restriction. Listed as an open decision (11.6).

## 3. Actions

All abort with a sentence that says what was missing. `[right]` = the sender must be the owner or an admin with it.

| action | who | does |
|---|---|---|
| `createRoom(name, title, description, picture, accent, private, keeper)` | anyone with chat keys | makes the room; the sender is the owner; public: the sender is its first member |
| `editRoom(name, title, description, picture, accent)` | [INFO] | |
| `setModes(name, announce, slow, defaults, timer, keep, newcomer)` | [INFO] | |
| `setRequests(name, on)` | [INVITE] | |
| `setPrivate(name, private)` | owner | public → private drops the member rows as they are swept (the list stops being kept); private → public starts empty |
| `setAdmin(name, account, rights, title)` | [ADMINS], rule above | makes or changes an admin; `rights == 0` removes |
| `resign(name)` | an admin | removes the sender's own row |
| `handOver(name, to)` | owner | `to` must have chat keys; the old owner becomes a plain member |
| `ban(name, account, reason, until)` | [BAN] | not the owner; an admin only by one who could remove that admin; removes the member row and any request; private room: `epoch += 1` (section 7) |
| `unban(name, account)` | [BAN] | |
| `mute(name, account, until)` / `unmute` | [BAN] | same limits as ban |
| `makeLink(name, id, label, expires, limit)` | [INVITE] | at most 32 links that are neither revoked nor expired |
| `revokeLink(name, id)` | [INVITE] | |
| `joinRoom(name)` | anyone with keys, not banned | PUBLIC room, requests off: member row. Requests on: a `Request` row |
| `joinByLink(name, id, sig)` | anyone with keys, not banned | the link is live (not revoked, not expired, `used < limit`); `sig` is the link key's signature over `(chain id, "chat room link", name, sender)`; `used += 1`; public room: member row; private room: a `Request` row marked with the link, which any device holding the key and the INVITE right (or the member permission "add members") answers by sealing the key to the joiner and calling `admit` |
| `approve(name, account)` / `deny(name, account)` | [INVITE] | public: member row; private: the row goes (the key travels sealed, off chain) |
| `admit(name, account)` | [INVITE], or a member where bit 4 is set and the request carries a live link | removes a link-marked request once the key has been sent |
| `leaveRoom(name)` | a member, or one with a request | removes the row |
| `closeRoom(name)` | owner | marks closed; rows go by `sweepRoom` |
| `sweepRoom(name, n)` | anyone | removes up to `n` rows that are over: expired bans and mutes, expired and used-up links older than a day, rows of a closed room. Whoever sweeps gets the storage credit |

Signature check for `joinByLink`: ECDSA over **secp256k1**, the curve of the account key roots (KEYS-DESIGN.md).
An earlier draft said P-256, for no better reason than that Chat's stand-in message keys (suite 1) are P-256, which
they are only because browsers' WebCrypto has P-256 and no k1. That reason does not reach a link key: it is made
and used inside the client plugin (Rust in wasm, never WebCrypto) and checked by the service, so it uses the
network's curve, and the chain's own signature-verifying service can check it. The cost of the check in resource
units is to be MEASURED before this is called done. No secret is ever sent in a transaction, so a watcher of the
transaction pool cannot take a link for itself: the signature names the joiner.

### The admin log
Every action above except `joinRoom`, `leaveRoom`, `sweepRoom` and a link join writes one `LogEntry` (actor, kind,
subject, a short detail such as the reason or the rights given). Queryable by pql, newest first, by room; a room
keeps the last 1024: the action that writes entry 1025 deletes the oldest (and is credited its storage). A table
and not history events, because queries are pql and a client must be able to rebuild "who had which right when"
(section 6) from it without an event index.

### Storage
Whoever writes a row pays for it; whoever deletes a row is credited it (unban, unmute, deny, approve, admit, leave,
revoke-then-sweep, sweep, the log's trim). Nothing is ever "refunded to the payer". Chain tests assert the
balance changes on both sides for each.

## 4. Queries (pql, the query service)

`room(name)`, `rooms`, `featuredRooms`, `searchRooms(text)` (public rooms only), `roomAdmins(room)`,
`roomMembers(room)` (public), `roomBans(room)`, `roomMutes(room)`, `roomLinks(room)`, `roomRequests(room)`,
`roomLog(room, before)`, `myRooms(account)` (memberships, admin rows, ownerships, requests), and
`standing(room, account) -> { owner, rights, title, member, banned_until, ban_reason, muted_until, requested }`,
the one question a client or a relaying node asks before it believes a line.

Live events (as today, `chat-wire::events`): room changed, admin changed, member changed, ban changed, mute
changed, request changed, link changed. A private room's events carry the room and the kind only.

## 5. Lines (off chain; pssz; in Chat's message schema, see MESSAGE-SCHEMA.md)

**As built** a line differs (one text body, no id of its own; delete and pin are notes): section 12 says what.

```
RoomLine { room: String, epoch: u32, id: [u8; 16], author: AccountNumber, author_version: u32,
           at_ms: u64, expire: u32 (section 13), topic: u32 (0 = the room itself), body: LineBody, sig: [u8; 64] }
LineBody = Text   { text ≤ 4000, reply_to: Option<[u8;16]>, mentions: Vec<AccountNumber> ≤ 16, media: Vec<MediaRef> ≤ 4 }
         | React  { to: [u8;16], emoji ≤ 16 bytes, on: bool }
         | Edit   { of: [u8;16], text }
         | Delete { of: [u8;16] }
         | Purge  { account }                 every line of that account
         | Pin    { of: [u8;16], on: bool }
         | Topic  { id: u32, title ≤ 64, closed: bool }
```

`sig` is by the author's chat signing key (version `author_version`, checked against the chain's key row) over the
packed line without `sig`, under a context label, exactly as a sealed message's is. A public room's line travels
clear (type `room-line`, marked clear). A private room's line is that same signed line sealed under the room key of
`epoch` (type `room-sealed`, marked sealed): the signature is inside, so only members learn who wrote it.

## 6. Who believes what (every client, and every node that relays)

**As built** the judge differs (it is handed the standing and rebuilds none; fewer rules): section 12 says what.

A line is dropped, silently and by everyone the same way, unless at the line's time:

1. the signature is the author's, by a key version the chain has for it;
2. the author is not banned and not muted;
3. public room: the author is a member; private room: the line opened under a key of an epoch that was current;
4. `Text`: member permission "send text" (and "send media and links" if it has media or a link), or the author is
   an admin or the owner; announcement mode: admins and the owner only; slow mode: the author's previous accepted
   line is at least `slow` seconds older (admins and the owner exempt);
5. `Edit`: the author of the line edited; `Delete`: its author, or [DELETE]; `Purge`: [DELETE];
   `Pin`: [PIN] or the member permission "pin"; `Topic`: [TOPICS]; `React`: as `Text` rule 2 and 3 only.

"A link" for rule 4 is decided by one function in chat-core (the text contains `://` or a `www.` word), so every
device decides alike.

**"At the line's time."** Received live (the line's `at_ms` within two minutes of the receiver's clock), a line is
judged against the chain as the receiver sees it now. Received later, as history from another member, it is judged
against the state rebuilt for `at_ms` from the admin log, whose entries are dated by the chain. That is why the
log is a table of bounded age and why history older than the log's oldest entry is shown under a line saying it
could not be checked against the room's rules of that time. A line dated in the future, or older than the history
the room serves, is dropped.

What this cannot do, and the screens say so in these words: **a deletion cannot recall what a device already
holds; a banned member keeps what they read.** A dishonest client can keep showing deleted lines. An author can
date a line a little wrong; receivers who were present judge by their own clock.

## 7. Private rooms

The room key of epoch `e` is 32 random bytes made on an admin's device. It reaches a member only sealed to that
member's chat key (message type `room-key`, sealed, through the ordinary mail path: `{ room, epoch, key }`).
Who is a member is a signed roster kept by the room's devices under the room key, authored by whoever admitted
(the same kind of signed log the small groups use), never on chain.

A ban in a private room adds one to `Room.epoch` on chain. Every device then refuses to send under the old epoch;
the first online device of the owner or of an admin with BAN or INVITE makes the new key and seals it to every
roster member except the banned. Until a member has the new key it can read nothing new: said on screen
("waiting for the room's new key"). The banned account keeps every line it already had.

Cost and cap, stated: a new key is one sealed slot per member, 32 slots per mail, so a rotation in a room of `n`
members is `ceil(n / 32)` mailbox transactions by the rotating admin. Proposed cap for private rooms: 256 members
(8 transactions a rotation). Beyond that needs a key tree; not designed here.

## 8. Carrying lines

Lines go member to member: `dock.peer` introductions, then data channels, a mesh of at most 16 neighbours per
device, each relaying to its neighbours what it accepted under section 6 (a line id is relayed once). Nothing is
relayed that was dropped, so a banned account's lines die at the first honest neighbour. History for one who was
away: the `history` call to any neighbour (the last 2000 accepted lines a room; standing lines, i.e. current pins
and topics, always). **If no member is online there is no history to fetch**; the room's `keeper` field names an
account whose device or node undertakes to stay online and relay, and nothing more is promised. A relaying node
service (an `x-` service on a node that holds lines for public rooms) would apply section 6 from chain state
directly; it is named here and not built.

The UI says how many are **present** (known to the introducer) and how many this device is **connected** to.

## 9. The network's own room

Name `everyone` (the slug), made at install, owner the `chat` account. Its title and picture are NOT copied: the
row's title is empty and every view shows the network's name and logo from Branding (`network_name`, `/network_logo`)
at the time of showing, so renaming the network renames its room. Pinned first in every list. Governance is the
owner's open decision (11.1).

## 10. A small group becoming a room (designed, not ruled, not to be built yet)

The group's admin makes a private room and writes one last operation in the group's signed log,
`Moved { room, epoch, key }`, sealed like any group operation. Each member's device, on reading it, joins the
room's roster with that key and shows the group as "continued in <room>"; the group's history stays where it is,
readable, and takes no new lines. Nothing about the group ever goes on chain except that a private room by that
name exists. Going back is not offered.

## 11. Open decisions (the owner's)

1. The network's room: owned by `chat` (nobody can moderate it until the owner of the network acts as `chat`) or
   by `root`/the producers; whether it can be handed over.
2. Cost and squatting: a room costs its rows' storage only. Whether names should cost more, or be gated.
3. Private rooms keep no member list on chain (working default). Consequences: the chain cannot count members;
   a link join and a join request ARE visible as transactions (account X used a link of room R) even though the
   standing list is not kept. Hiding that too means taking links off chain, which loses the chain-enforced limit.
4. Private-room cap (256 proposed) and rotation cost.
5. The cost of the k1 signature check for link joins: to be measured.
6. Per-member exceptions to the defaults (beyond mute): not designed.
7. Log length (1024) and what the screens say about unverifiable older history.
8. Whether a public room's lines should also be readable by non-members (today: only members relay to members).
9. Conversion of a small group (section 10).

## 12. Build order and what proves each step

1. **Service and queries.** Chain tests, one per edge: an admin without the right refused (each right); a moderator
   cannot name admins; an admin cannot give a right it lacks, nor touch a stronger admin; owner hand-over; ban and
   mute of the owner refused; expired ban and mute no longer bind and can be swept; link: expired, revoked, used
   up, wrong signature, signature for another account, all refused; requests approve/deny; private-room ban bumps
   the epoch; the log's entries and its trim; storage: payer and credited deleter for every row kind.
   NOTE: this changes the `Room`, `Member`, `Ban` rows and adds five tables. On the scratch chain that cannot be
   reset this would need more retired declarations (see the service's tables 5 to 9); the coordinator is to be
   told before any are added.
2. **chat-core.** `RoomLine` and its bodies, sign and verify, the judgement of section 6 as one pure function of
   (line, standing at that time, room settings), the state-at-time rebuild from log entries, the link rule. Tests
   table-driven over every body kind and every refusal.
3. **Client plugin and screens.** Rooms landing (public rooms: name, branding, admins), the room, room info
   (members by role, permissions, bans, mutes, links, requests, log), the role editor; phone width per HIG; the
   honest sentences of section 6.
4. **Terminal view.** list rooms, show a room and its log, say a line.

Built so far: the registry of DESIGN.md's stage G (rooms with text names, one admin list, bans, the default room
row), which step 1 replaces.

**Built in chat-core, of step 2** (`core/src/room.rs`, `core/src/clear.rs`, `core/src/label.rs`,
`core/src/held.rs`; public rooms only). Where this differs from sections 5 and 6, this is what is built:

- **The line.** `RoomLine { line: RoomLineSigned, sig }`, type `room-line`, clear. `RoomLineSigned { room, salt,
  author, author_version, at_ms, expire, text, reply_to, after }`. It has one body, a text of 1 to 2000 bytes. It
  carries no id, no epoch, no topic, no mentions and no media. `salt` is 16 random bytes of the writer: they name
  nothing, and with them nobody who holds the id of a line that was taken back can try guesses of its text
  against the id. `after` names at most 3 of the newest messages the writer's device held. `sig` is by the
  author's chat signing key over `signed` = SHA-256(the line's label, the packed `RoomLineSigned`).
- **The note.** Taking a line back and pinning are not bodies of a line. They are a second signed record,
  `RoomNote { note: RoomNoteSigned { room, author, author_version, at_ms, what }, sig }`, type `room-note`, clear,
  signed as a line is, under a label of its own. `what` is `Delete { id, signed: 32 bytes or none }` or
  `Pin(an id or none)`; none: nothing is pinned. React, edit, purge and topic are not built.
- **The computed id.** No line and no note carries an id. Its id is the first 16 bytes of SHA-256(an id label,
  the author as 8 bytes little endian, `signed`); a line's and a note's are under two labels. So nobody picks an
  id, and a copy of a line that another member signs is another line and shadows nothing. Every label of a digest
  comes from one table (`label.rs`) in which no label begins another. Known and accepted: with about 2^64 work an
  author can make two lines of its own with one id, and so can two authors together; a device shows the one that
  came first.
- **The judge** (`judge_line`, `judge_note`) is the one door that says a line or a note is good: nothing else
  verifies one. It is a pure function of the line, the receiver's clock, and what the CALLER read from the chain:
  the writer's key row and standing (member, when it joined, removed, its rights) and the room's name, whether
  only administrators write, its wait after joining, and its timer. It rebuilds no standing for a past time:
  which standing a line is judged by is the caller's. Dropped, and for the first of these reasons that holds: its
  id was accepted before; it is not its author's; it is signed for another room; its author was removed; its
  author is no member; it was written sooner after joining than the room's wait; a line, where only
  administrators write, by one who is none; a note its author may not say; dated more than two minutes ahead of
  the clock, or, live, more than two minutes behind it; a line at or past its end; live, faster than ten at once
  and then one a second. What comes as history skips the clock's earlier side and the rate, and nothing else.
  What is dropped is not passed on. Bans and mutes that end, member permissions, slow mode and the link rule are
  not built.
- **A note's right.** Pin, and no pin: the right to pin. Delete: the right to delete; or the line's own author,
  which the note itself shows: it hands on the 32 bytes that the line's author signed, and the id of (the note's
  author, those 32 bytes) is the id named. A device needs to hold nothing of the line, and nothing waits for a
  line to come. A delete acts on lines only: the 32 bytes of a note give no line's id.
- **The pin that holds** (`Pinned`): of the notes about the pin that the judge accepted, the one with the latest
  time its author signed, and of two of one time the one with the larger id; "nothing is pinned" is such a note
  too. Every device that believed the same notes holds the same pin, in whatever order they came.
- **The walk** (`missing`, `earlier`): the messages that held lines name in `after` and the device does not hold
  are missing; and what lies before the oldest held message is one of five states (more to ask for, arriving,
  none to be had now, the room's start, and not kept: the device itself dropped what was there, to stay within
  what it keeps), from what the peers asked have answered. The request's wire form is the ask below.
- **Of section 13 only this is built:** "From SEND", for a public room's line. A line carries `expire` inside
  what it signs; the caller hands the judge the room's timer; one function (`line_end`) says a line's end: the
  line's time, and then the smallest non-zero of the two, in seconds (neither: it does not end). The judge drops
  a line at or past its end, live and as history. A note has no end. A held line whose end has come is read no
  more, and of a pin that names it a page reads the id and no line (the room a device keeps, below). Not built:
  "From READ", the timers of small groups and direct chats, the mailbox's `ttl`.
- **The room's name** is one type, `RoomName` (`core/src/wire.rs`): the room's key on the chain as text, 3 to 32
  bytes. The records of a room, the judge and the value below hold it as that type and as nothing else; if a
  room is to be named by an account, it changes in that one place.
- **The ask and its answer** (`room-ask`, `room-answer`): clear and unsigned, the two halves of the call
  `earlier` on a room's carrier, kept by nobody. The schema's number is 3. `RoomAsk { room, wanted, range, most
  }`: at most 64 ids, and a range of places. A place is `RoomKey`, a line's time and then its id; inside
  `RoomRange { after, before }` is after < key < before, and no `after` is everything below. `RoomAnswer { room,
  notes, lines, whole, start }`: at most 65 notes and 64 lines in at most 16320 bytes, so that the call's
  envelope is within one frame of a room's carrier (16384 bytes). Nothing is believed for an answer's sake: each
  line and each note in it is signed by its author and judged by the device that asked. `most` 0 with a range
  is an ask for notes alone (the notes made since, below).
- **The room a device keeps** (`HeldRoom`, `core/src/held.rs`): one pure value that is everything a device holds
  of one public room, and the only way in and out of it. It is handed a line or a note with the time and with
  what the caller read from the chain, has it judged, and answers what became of it, whether the device passes
  it on (only what came live and was kept; history never), and which rows the caller's store is to put and to
  drop. Everything it keeps is bounded by a number handed in or a constant:
  - **Slots**, in the order of (time, id), at most `keep` (2000; never fewer than 2). A slot is a line; or a line
    that was taken back: it keeps its place, without its text, with the delete note that holds; or a line whose
    end has come: its place and its id. Over the bound the oldest slot leaves and the edge rises to it. Nothing
    at or under the edge is taken again, and the edge never moves back: a line that was held and taken back
    never returns.
  - **Marks**: a believed delete of a line the device does not hold, in an order of their own (the note's time,
    the line's id), at most `keep`, none at or under the edge. A mark takes no slot, so a member sending only
    deletes pushes out no line. Its line is not taken while the mark is kept.
  - **The pin**: the pin note that holds is kept, to be given on. The pinned line is never the slot that leaves
    for the bound; when the pin moves away from a slot at or under the edge, the slot leaves at once.
  - **The floor**: the lowest place the device was filled down to in order, by a line handed in by itself or by
    the lines an answer gave in their turn for what lies below it. It never moves up. A line that came to stand
    below it otherwise (asked for by its id, or the pinned line of a first answer, which goes before its turn)
    stands apart: nothing is asked for its sake, and a page is told that something is missing above it.
  - **The ceiling**: one time. The notes dated up to it were asked for and given (the notes made since,
    below). It never moves back.
  - **Rates** of 4096 writers at once, in memory. A writer whose time has come is let go; a live line or note of
    one more writer is not taken. A rate is charged for what is passed on and for nothing else.
  - **What a page reads**: the lines held and not ended, each with whether something before it is missing (it
    is the lowest of a row of lines that name unknown messages, or the first line above what stands apart); the
    pin; the walk's state, which is of what lies below the floor.
  - **Rows**: `RoomRow { room, n, what }`, the head (row 0: the edge, the floor, the ceiling, the pin note) and
    one row for each slot and each mark, at most 2298 bytes each. The value made again from its rows is the
    value, but for the rates, for what it remembers of asking, for its round of asking for notes, which is
    to begin, and for whether it asked for the lines written since.
- **Asking** (`HeldRoom::ask`). By id: what held lines name and the device does not know, at most 64, what the
  newest lines name first; and the pinned message while the device does not know it. By range: the newest gap,
  from the slot below the lowest of the lines in a row that name unknown messages up to that line. A gap that an
  answer left as it was is passed over, and the next is asked. With no gap left: everything below the floor,
  once; that is the request the walk reads, and only an answer to that ask is counted for it, once for each
  peer asked (at most 64). With the edge set nothing below the floor is asked. What is remembered of asking
  counts only while the floor and the ids missed are what they were, and until a peer comes that was not
  asked.
- **Answering** (`HeldRoom::answer`): only what a page of the answerer reads. To a first ask (its range is
  everything) the pin note and the pinned line, before anything else. Then what was asked for by id: the line;
  of one that was taken back, the delete note. Then the range's lines from its newest end; then the notes dated
  inside the range: the pin note, the delete notes of lines the answerer held, those of lines it never held,
  each kind the newest first. No line after one that did not go in, and no note after one that did not; then
  the answer says it is not whole. It says the room starts there only when it is whole, of a range with no
  `after`, by a device whose own state is the start.
- **Taking an answer** (`HeldRoom::take_answer`): the caller hands the ask back with it. Taken, as history, the
  notes before the lines: a line whose id was asked for or whose place is inside the range; a note that names
  an id asked for or is dated inside the range. Nothing else in it is taken; and nothing of a writer the caller
  knows nothing of yet: it reads of the writer and hands the answer in again, and only then is the answer
  counted and does the floor come down. In their turn are the lines inside a range that does not begin under
  the floor (an answer gives a range from its newest end) that were not asked for by their ids and, of a first
  answer, are not the line its pin note names: the floor comes down to the lowest of them that is held. A line
  outside what was asked brings no floor down, though the device holds it (CHANGED: until now any peer could
  answer a gap's ask with a line the device held apart below the floor, and the device then read everything
  between as filled in order and no longer asked for it). An answer taken twice changes nothing the second
  time.
- **The notes made since** (`HeldRoom::ask_notes`). A note is dated when it is made, not where its line stands:
  a delete made today of last week's line is dated today, where no gap is and nothing below the floor reaches.
  A device that was there took it as it was written. One that was away asks for it by the note's own date, of
  whichever peer kept it: a note is its author's by its signature and its right is the chain's word, so it is
  believed from any peer, and its author need not be there.
  - **A round** of asking begins once after the value is made or made again, and once after each peer that
    comes: one ask for the notes alone (`most` 0, no ids), from the ceiling's time on; with no ceiling yet,
    from the beginning. It is asked when a peer comes and never by a clock: the value is handed no time for
    it.
  - **This changes one order of the answer.** To an ask for notes alone the answerer gives no line, and the
    notes inside the range THE NEWEST FIRST, WHATEVER THEY ARE: the pin note, the deletes of lines it held
    and the deletes of lines it never held in one order, by the note's time and then the note's id. (To an
    ask that asks for lines too the notes go by their kind, as said under Answering; nothing of that
    changed.) Why: an answer holds 65 notes, and what did not go in can only be asked for from where the
    answer was cut, downward. An answer in the order of the kinds that is cut among the deletes of held lines
    has given none of the deletes of lines never held; asked on from the cut down, every one of those dated
    above the cut would never come, and the device would go on reading lines that were taken back. So a cut
    must be by date: one order for all notes, and the cut a place in it. The place is the note's time and, of
    two notes of one millisecond, the note's id, so that the next ask begins exactly under the last note
    given: none is given twice and none of one millisecond is passed by.
  - **Each peer is followed by itself.** An answer of 65 notes may have more under it, and what became of it
    says the next ask for that peer and for no other (`AnswerTook::more`): the same range, up to the place of
    the lowest note it gave. An answer of fewer: that peer is done. No line of such an answer is taken for
    its range, and the floor does not come down by it.
  - **Two bounds, each a constant named once (`core/src/wire.rs`) with its reason.** A round counts the
    answers of at most 64 peers (`ROOM_ASK_PEERS`; a device has at most 16 neighbours). One peer is asked at
    most 62 times in a round (`ROOM_NOTE_PAGES`): a device keeps at most 2000 delete notes with its slots,
    2000 marks and one pin note, and an answer gives 65 of them, so 62 answers are every note an honest peer
    can hold. A peer that still gives a full answer then is making work, and is left. A peer that was not
    asked is not followed and not counted.
  - **The ceiling rises** only when a peer is done: to the time of the newest note that peer gave in the
    round which the judge believed (then, or when the device first took it), less the judge's own two
    minutes, by that constant's name (`ROOM_LIVE_WINDOW_MS`: a note dated that much before another may still
    be on its way as it is written). It is capped by the device's own time: a note dated later than the time
    the answer is taken at counts as dated then, so a writer whose clock runs ahead (the judge believes up to
    two minutes) puts no ceiling above that time less the two minutes, where a note may still be on its way.
    A note outside what was asked is not judged and raises nothing, whatever its date; and an answer counts
    only once the caller knows of every writer in it. A note dated later than the device's time and those
    two minutes is refused by the judge however it arrives, as history too, so it raises nothing and no
    ceiling stands above the time an answer was taken at less the two minutes. Never on a word that nothing
    is new: two devices that come back together and ask each other first leave each other's ceiling where it
    was, and the peer that has the notes is asked from there.
- **The lines written since** (`HeldRoom::ask_newer`). A line names the lines before it, so a device learns
  that lines are missing as soon as one newer line comes. If nobody writes after, none comes: a device that
  came back would read the room as it left it. So once after the value is made or made again, and once after
  each peer that comes, it asks for what stands above its newest slot: an ask like any other (a range, no
  ids; no new type, nothing kept), answered and taken as any other is. The answer gives that range from its
  newest end. Where more was written than an answer holds, the lowest line that came names one the device
  does not hold: that is a gap, and it is asked down as every gap is. A device that holds nothing of the room
  asks nothing here; its first ask is for everything. It is asked when a peer comes, never by a clock.
- **Limits, as built.** A line the device never held can come when its mark has left as the oldest. A line at or
  under the edge is not taken for being pinned. A device that never held a line that has ended misses its id
  for good, and its state before the oldest message is then "none", never the start. With the edge set, what
  the lowest lines name is taken for what the bound dropped, so a real gap among those lines is not asked for.
  A note made while a device was away reaches it only from a peer that kept it: the pin note that holds, and
  the deletes that the peer's slots and marks hold. If every peer asked in one coming-back leaves a note out
  and one of them gives a newer true note, later peers are not asked for it. Of a peer that keeps more notes
  than a device of 2000 slots can, the oldest are not asked for. The notes dated within two minutes under
  the ceiling's note, or under the time it was taken at if that is earlier, are given again in every round.
  Of the lines written while a device was away, a peer can
  leave some out, as in any answer; the next peer that comes is asked again. A line dated under the device's
  newest slot (one writer's clock may be up to two minutes ahead of another's) is not in what is asked: it
  comes when a line that came names it. A gap is known only by what lines name: under a line that names
  nothing, nothing is asked. To an ask that
  asks for lines an answer gives at most 65 of the notes dated inside the range, by their kind; a note that
  did not go in comes only with a round of asking for notes. Lines in a gap that an answer filled from its
  newest end are asked on only while the lowest that came names another. Two devices that took the same
  lines and notes read the same page in whatever order they came, while neither has dropped for its bound.

## 13. Self-deleting messages (owner's ruling; rooms, small groups and direct chats alike)

**The chat's timer.** Off, or a number of seconds from 5 up to 4 weeks (`timer: u32`, 0 = off).
- Room: `Room.timer`, on chain, set with `setModes` by [INFO]; in the admin log.
- Small group: one more operation in the group's signed log, `What::Timer(u32)`, by any member (as the name and
  the picture are).
- Direct chat: a signed, sealed message `Body::Timer(u32)` from either side; the later `at_ms` holds.

**The message's own timer.** Every line and message carries `expire: u32` seconds (0 = none of its own). A sender
may choose SHORTER than the chat's timer, never longer. The rule is one function in chat-core, used by everyone:

    life = the smallest of the non-zero values among (the chat's timer at the line's time, the line's `expire`)
    end  = at_ms + life            (no non-zero value: the line does not end)

So a line that asks for longer than the chat allows is not refused, it simply lives the chat's time: nothing
depends on a race between a timer change and a line in flight. A change of the chat's timer binds lines sent
after it and never revives or shortens what was already sent.

**Two clocks (owner's ruling).**

*From SEND: the sender side's.* The life above (the chat's timer as the default, the sender may shorten) travels
with the message and runs from `at_ms`. That is what lets every holder act at the same moment without talking to
each other:
- a client refuses a line at or past its end on arrival, and deletes the row (text, media, thumbnails, the search
  entry) when the end comes, whether or not it was read; a short line "a message ended" is NOT left behind;
- a relaying device or node refuses to pass, serve as history, or keep it;
- the mailbox: the sender sets the mail's `ttl` so the row's expiry IS that end (never later; the 30-day cap still
  applies and is the smaller of the two). The expiry index clears it, and whoever clears it is credited the
  storage;
- a provider holding history (section 14) holds a line no longer than its batch, and a batch never outlives the
  longest life in it once the chat has a timer.

*From READ: the receiver's own, and nobody else's business.* Each person may set "remove what I have read after
…": one default for all chats and an override per chat. It is a setting of the RECEIVER: kept in their sealed app
settings in Files (`apps/chat/…`, sealed with the app's own key like the rest), never sent to the sender or to
anyone, in no frame, receipt or handshake, and enforced only on the receiver's own devices. The moment of reading
is shared among the receiver's own instances (the own-device state of DESIGN.md: a `read at` time per message, the
EARLIEST one holds), so the clock starts once, at the first read on any of their devices, and every one of their
devices removes the message at the same time.

On the receiver's devices a message goes at **whichever end comes first**:

    gone_at = the smaller of (end from send, if any) and (first read + the receiver's timer, if set and read)

The sender cannot tell whether a receiver has such a setting. (A read receipt, where the receiver sends them, says
when it was read and nothing about what happens next.)

A reader who was away longer than the life of a message never sees it. The settings say so, and say this:
**"This removes the message from devices that follow the rule. It cannot force another device to delete, and it
cannot stop someone copying it first."**

## 14. History limits (rooms)

Two settings of a room, on chain, set by [INFO], in the admin log:

    keep:     All | Days(n) | Count(n)          how much history the room keeps at all
    newcomer: Nothing | Last(n) | AllKept       how much of the kept history one who joins is given

**Batches.** A room's lines are grouped by day: `batch = at_ms / 86 400 000`. In a private room each batch has
its own key, and the keys form a one-way chain per epoch:

    C(e, d+1) = HKDF(C(e, d), "chat room chain")        the chain key of the next day
    B(e, d)   = HKDF(C(e, d), "chat room batch")        seals the lines of day d

Holding `C(e, d)` gives every later day and no earlier one. That is what makes the limits more than a promise
between honest clients:
- **Past the limit, a member drops the batch and its key**: it advances its stored chain key to the oldest day it
  may keep and deletes the lines before it. `Days(n)`: batches older than `n` days. `Count(n)`: lines beyond the
  newest `n` are deleted one by one, and the chain advances past any day left empty.
- **A newcomer is given `C(e, d)` for the oldest day it is allowed** and nothing earlier: `Nothing` = today's key
  as of joining; `Last(n)` = the day holding the n-th newest line; `AllKept` = the oldest kept day. It cannot
  derive what came before, whoever later sends it old sealed lines.
- A new epoch (after a ban) starts a new chain; the old epoch's chain is kept, advanced, and dropped by the same
  rule.
- **A provider** keeping history for the room keeps it as sealed files, one per (room, epoch, day), pinned in
  Files; past the limit the file is unpinned (the one who unpins is credited). The provider never has a key.

A public room has no keys (its lines are clear): there the limits are what honest devices and relaying nodes
keep and serve: past `keep` they delete; to a newcomer's `history` call they answer only what `newcomer` allows.

**Pinned messages** are exempt from the history limit and NOT from their own timer (default, flagged): a pin is a
standing line that carries the pinned line whole, and standing lines are re-sealed into the current batch, so a
newcomer can read a pin whose day it has no key for; when the pinned line's own end comes it goes like any other.

Honest wording in the room's settings: **"Members' devices and the room's providers drop history past this limit,
and new members are never given the keys to it. Nobody can force another device to delete what it already has."**

Small groups and direct chats have timers (section 13) and no history limit in this design.

## 15. What proves sections 13 and 14

- an ended line is refused on arrival and removed at its end by the client, and refused by the node-side check
  (the same chat-core function, called as a relaying node would);
- shorter-not-longer: a line asking for more than the chat's timer lives the chat's time; one asking for less
  lives its own; a timer change does not touch lines already sent;
- the mailbox row's expiry equals the timer's end (chain test on `send`'s `ttl` as the plugin sets it; a walk that
  reads the row's `expires`);
- a newcomer's key hand-off respects `newcomer`: with `Nothing` and `Last(n)` the earlier day's sealed lines do
  not open with what it was given;
- at the limit the batch key is gone: after the advance, a stored sealed line of the dropped day no longer opens
  on that device;
- a pin survives the limit and ends with its own timer;
- the receiver's timer never appears in any outgoing frame (a test that packs every outgoing type with the setting
  on and off and compares the bytes, and a walk that records all frames of a session);
- a read on instance A starts the clock on instance B, and B removes the message at the same time as A;
- the earlier-of-two rule, both ways round.

Added open decisions: (10) closed by the owner: two clocks, section 13; (11) pins exempt from the limit but not from
their timer; (12) whether small groups and direct chats should have history limits too; (13) batch length (a day).
