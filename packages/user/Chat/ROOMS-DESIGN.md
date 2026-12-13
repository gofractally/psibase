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
            owner: AccountNumber, private: bool, announce: bool, slow: u32 (seconds, 0 = off, ≤ 3600),
            requests: bool, defaults: u32 (member permission bits), epoch: u32 (private: the key's number),
            created: u32, members: u32 (public rooms; 0 for private), admins: u16, bans: u32, log_next: u64,
            log_first: u64, keeper: Option<AccountNumber> }
Admin     { room, account, rights: u32, title: String ≤32, by: AccountNumber, at: u32 }        key (room, account)
Member    { room, account, at: u32 }                 key (room, account); second key (account, room). PUBLIC rooms only
Ban       { room, account, by, reason: String ≤160, until: Option<u32>, at: u32 }                key (room, account)
Mute      { room, account, by, until: u32, at: u32 }                                             key (room, account)
Link      { room, id: Vec<u8> (33: a compressed P-256 public key), by, label: String ≤32,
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
| `setModes(name, announce, slow, defaults)` | [INFO] | |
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

Signature check for `joinByLink`: P-256 ECDSA in the service's wasm (the `p256` crate chat-core already uses). Its
cost in resource units is to be MEASURED before this is called done; if it is too dear the fallback to propose is
the chain's own signature-verifying service. No secret is ever sent in a transaction, so a watcher of the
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

```
RoomLine { room: String, epoch: u32, id: [u8; 16], author: AccountNumber, author_version: u32,
           at_ms: u64, topic: u32 (0 = the room itself), body: LineBody, sig: [u8; 64] }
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
5. P-256 verification inside the service for link joins: to be measured.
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
