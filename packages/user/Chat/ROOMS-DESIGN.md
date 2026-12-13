# Chat rooms: design (written before the build; nothing in this file is built unless section 12 says so)

Step 1 (the service and its queries) IS BUILT: sections 2, 3, 4 and 9 below say what the chain does, and where the
build had to differ from the first draft the difference and its reason are marked **As built**.

Owner's ruling: "groups need the feature set of Telegram chat groups (admins, moderators, ban lists)". This is the
design for ROOMS. The small sealed groups of DESIGN.md (at most 32 members, a signed operation log inside the
encryption, one admin whose one extra power is removing people) stay exactly as built. A room is the large kind:
its government is on chain, its lines never are.

Words used: the **owner** of a room (one account, can hand the room over), an **admin** (an account with a set of
rights), a **moderator** (an admin with the preset of rights below; not a separate kind of row), a **member**.
A room is **public** or **invite-only**. "Invite-only" is the word for people, in every screen and sentence; the
row's field and the action that sets it keep the name `private` (`Room.private`, `setPrivate`), and where this
document says "private room" below it means the invite-only room.

**Owner's ruling on membership** (his words): "Public rooms: any psinet account may join until banned.
Invite-only rooms: members only, potentially mods and owner or owner only... owner decides who can invite."
- PUBLIC: any account of the network joins by itself (`joinRoom`): no invitation, no request, nobody's approval.
  The ban is what keeps somebody out, and nothing else does. A public room has no invite links and no requests.
- INVITE-ONLY: only the invited get in. WHO MAY INVITE is a setting of the room that the owner, and only the
  owner, sets (`Room.invite`, `setInvite`), one of three: any member / the owner and the admins with the invite
  right ("moderators and owner"; a new room's) / the owner only.
Sections 2, 3, 4, 7 and 11 are as built to this ruling.

## 1. What is on chain and what is not

| On chain (the `chat` service; pssz rows, pql queries) | Never on chain |
|---|---|
| the room, its owner, its settings | any chat line, reaction, edit, deletion, pin, topic |
| admins, each with rights and a title | a private room's member list (working default, see 11.3) |
| bans, mutes | a private room's key |
| an invite-only room's invite links (a public key, never the secret) | an invite link's secret |
| an invite-only room's join requests while they wait | read state, typing, presence |
| who may invite into an invite-only room | an invitation a member's device gives (11.21) |
| a public room's member list | |
| the admin log | |

Every action below is an admin action or a person's own join/leave. A room with ten thousand talking members and no
admin activity writes nothing.

## 2. Rows

Limits are constants in `chat-wire::limits`; the numbers here are the proposal.

```
Room      { name: String (slug, 3..32, the key), title: String ≤64, description: String ≤160,
            picture: Vec<u8> (Files content id or empty), accent: u16,
            owner: AccountNumber, private: bool, announce: bool, slow: u32 (seconds, 0 = off, ≤ 3600), timer: u32,
            keep_kind: u8, keep_n: u32, newcomer_kind: u8, newcomer_n: u32 (sections 13, 14),
            requests: bool, defaults: u32 (member permission bits), invite: u8 (who may invite), epoch: u32 (private: the key's number),
            created: u32, members: u32 (the member rows), admins: u16, bans: u32, log_next: u64,
            log_first: u64, keeper: Option<AccountNumber>, closed: bool }      second key (owner, name)
Admin     { room, account, rights: u32, title: String ≤32, by: AccountNumber, at: u32 }        key (room, account); second (account, room)
Member    { room, account, at: u32 }                 key (room, account); second key (account, room). PUBLIC rooms only
Ban       { room, account, by, reason: String ≤160, until: Option<u32>, at: u32 }                key (room, account); second (room, until, account)
Mute      { room, account, by, until: u32, at: u32 }                                             key (room, account); second (room, until, account)
Link      { room, id: Vec<u8> (33: a compressed secp256k1 public key), by, label: String ≤32,
            expires: Option<u32>, limit: Option<u32>, used: u32, revoked: bool, at: u32 }        key (room, id)
Request   { room, account, link: Vec<u8> (the link used, or empty), at: u32 }  key (room, account); second (account, room)
LogEntry  { room, seq: u64, at: u32, actor: AccountNumber, kind: u8, subject: Option<AccountNumber>,
            detail: String ≤200 }                                                               key (room, seq)
Featured  { fewer, older, name }                     as today: the order of the landing page, public rooms only
```

**As built** (service tables 9 to 17, in the order above; limits in `chat-wire::limits`, rights in
`chat-wire::rights`, member permissions in `chat-wire::permissions`):
- TABLE NUMBERS. The main line's first registry (DESIGN.md's stage G) is installed on the scratch chain under
  the numbers 5 to 8, with rows. `Packages::setSchema` (../Packages/TABLE-RETIREMENT.md) takes a declared table
  only if it continues the last declaration of its number (optional members appended, the same indexes) or if
  nothing is stored under the number. None of the four rows of this registry continues what its number held, so
  the whole registry has numbers of its own and the old four are retired (`RETIRED_TABLES = [0, 5, 6, 7, 8]`;
  `cleanup(max)` deletes their rows, anybody calls it, and whoever calls is credited the storage they free):

  | number | main line (recorded on the chain) | this registry | what was done |
  |---|---|---|---|
  | 0 | retired (the key directory) | retired | as the main line |
  | 1 to 4 | Counter, Mail, Body, Inbox | the same | untouched |
  | 5 | RoomTable (`creator`, `admins: Vec`, `public`; no second key) | none | RETIRED. The new `Room` drops members of the old row and has a second key: no continuation |
  | 6 | MemberTable `{ room, account }` | none | RETIRED. (`at` could have been appended as an option, but a member row means nothing without its room's row, which is gone: no old member attaches to a new room of the name) |
  | 7 | BanTable `{ room, account }`, no second key | none | RETIRED. The new `Ban` has a second key (by end) |
  | 8 | FeaturedTable | none | RETIRED. The same row type, but its rows are the places of rooms that are gone |
  | 9 | none | RoomTable | new number |
  | 10 | none | AdminTable | new number |
  | 11 | none | MemberTable | new number |
  | 12 | none | BanTable | new number |
  | 13 | none | MuteTable | new number |
  | 14 | none | LinkTable | new number |
  | 15 | none | RequestTable | new number |
  | 16 | none | LogTable | new number |
  | 17 | none | FeaturedTable | new number |

  WHAT HAPPENS TO THE OLD ROWS: nothing reads them. They lie under 5 to 8 until `cleanup` has deleted them (each
  key counts: a row, and each key of a second index). THE NETWORK'S OWN ROOM is made again in table 9 by `init`,
  which the package's postinstall runs as `chat` at every install: it finds no room of the name in the new table
  and makes it (owner `chat`, empty description, no admins). What the old default room said of itself, and its
  admins, are not carried over; every other room of the old registry, with its members and bans, is gone, and
  its name is free. (Open decision 19.) No table is declared under two shapes and no action reads a retired row.
- `keep` and `newcomer` are each two plain fields, a kind and a number (`chat-wire::history`: `KEEP_ALL`,
  `KEEP_DAYS`, `KEEP_COUNT`; `NEWCOMER_NOTHING`, `NEWCOMER_LAST`, `NEWCOMER_ALL_KEPT`; days 1 to 3,650, lines 1 to
  1,000,000). No row, action or event in this tree carries an enum with a value in it, and a key, an action's
  argument and a pql answer all have to; two numbers do everywhere.
- `Room.closed` is new: "marks closed" needed somewhere to be marked. A closed room is no room to every action but
  `sweepRoom` and to every query, and its row is the last of its rows to be swept.
- `Room.members` counts member ROWS. Of a private room that is 0, or the rows left from when it was public until
  they are swept; the queries say 0 for a private room.
- The second keys are what the actions and queries need and nothing more: a room's bans and mutes in the order
  they end (so a sweep finds what has ended without walking the list), and an account's ownerships and admin rows
  (for `myRooms`).
- There is NO cap on a room's bans (the earlier registry had 1,024): whoever bans pays for the row, and nothing
  walks the list. A room has at most 64 admins, 32 links in use and 64 link rows.
- A new room: member defaults text and media, `keep` all, `newcomer` all that is kept, requests off, `invite` 1
  (the owner and the admins with the invite right); `epoch` 0 for a public room and 1 for an invite-only one.
- `Room.invite` (`chat-wire::invite`: 0 `MEMBERS`, 1 `ADMINS`, 2 `OWNER`) is new, from the ruling above. It says
  something of an invite-only room only. `Room.requests` too is an invite-only room's: a public room never has
  it on.

Rights of an admin (bits of `rights`):

| bit | right | lets the holder |
|---|---|---|
| 1 | INFO | change title, description, picture, accent, slow mode, announcement mode, member defaults |
| 2 | DELETE | delete anyone's line, delete all lines of an account (both are signed lines, section 6) |
| 4 | BAN | ban, unban, mute, unmute |
| 8 | INVITE | in an invite-only room where the owner lets admins invite: make and revoke links, approve, deny and admit requests, turn requests on or off |
| 16 | PIN | pin and unpin |
| 32 | TOPICS | open, rename, close topics |
| 64 | ADMINS | name and remove admins, within the rule below |

**Moderator** = the preset `DELETE | BAN | INVITE` (delete, mute, ban, approve). The screens offer "Moderator" and
"Admin (choose rights)"; the chain keeps only the bits.

The **owner** holds every right, always, and has no `Admin` row. Only the owner hands the room over, makes it
invite-only or public, says who may invite, or closes it.

Rule for ADMINS (Telegram's, stated exactly): a holder of ADMINS may give another account only rights it holds
itself, may change or remove only an admin all of whose rights it also holds, and never changes its own row except
to give it up. So a moderator (no ADMINS) cannot name anyone, and an admin cannot make someone stronger than itself.

Member permissions (bits of `Room.defaults`; what a member who is not an admin may do):

| bit | permission |
|---|---|
| 1 | send text |
| 2 | send media and links |
| 4 | not used. (It was "add members". Who may invite is not a member permission an admin sets with the modes: it is `Room.invite`, the owner's. `setModes` refuses the bit.) |
| 8 | pin |

Default for a new room: text and media. Announcement mode is the same as clearing bit 1 and 2 for members, kept as
its own flag because that is how people think of it and so that turning it off restores what was there.

Not in this design: per-member exceptions to the defaults (Telegram's "restrict this member"). A mute is the one
per-member restriction. Listed as an open decision (11.6).

## 3. Actions

All abort with a sentence that says what was missing. `[right]` = the sender must be the owner or an admin with it.

| action | who | does |
|---|---|---|
| `createRoom(name, title, description, picture, accent, private, keeper)` | anyone | makes the room; the sender is the owner; public: the sender is its first member |
| `editRoom(name, title, description, picture, accent)` | [INFO] | |
| `setModes(name, announce, slow, defaults, timer, keepKind, keepN, newcomerKind, newcomerN)` | [INFO] | all the modes at once |
| `setRequests(name, on)` | who invites | invite-only rooms: whether one who is not invited may ask and wait |
| `setInvite(name, who)` | owner | invite-only rooms: who may invite, 0 any member, 1 the owner and admins with the invite right, 2 the owner only |
| `setPrivate(name, private)` | owner | public → invite-only drops the member rows as they are swept (the list stops being kept); invite-only → public starts with the owner alone, requests off |
| `setAdmin(name, account, rights, title)` | [ADMINS], rule above | makes or changes an admin; `rights == 0` removes |
| `resign(name)` | an admin | removes the sender's own row |
| `handOver(name, to)` | owner | `to` must be an account of the network; the old owner becomes a plain member |
| `ban(name, account, reason, until)` | [BAN] | not the owner; an admin only by one who could remove that admin; removes the member row and any request; private room: `epoch += 1` (section 7) |
| `unban(name, account)` | [BAN] | |
| `mute(name, account, until)` / `unmute` | [BAN] | same limits as ban |
| `makeLink(name, id, label, expires, limit)` | who invites | invite-only rooms; at most 32 links that are neither revoked nor expired |
| `revokeLink(name, id)` | who invites | |
| `joinRoom(name)` | anyone not banned | PUBLIC room: a member row, at once, by itself. INVITE-ONLY room with requests on: a `Request` row; with requests off: refused |
| `joinByLink(name, id, sig)` | anyone not banned | the link is live (not revoked, not expired, `used < limit`); `sig` is the link key's signature over `(chain id, "chat room link", name, sender)`; `used += 1`; invite-only rooms only: a `Request` row marked with the link, which a device of one who invites answers by sealing the key to the joiner and calling `admit`. A public room has no links |
| `approve(name, account)` / `deny(name, account)` | who invites | the request row goes (approved: the key travels sealed, off chain) |
| `admit(name, account)` | who invites | removes a link-marked request once the key has been sent |
| `leaveRoom(name)` | a member, or one with a request | removes the row |
| `closeRoom(name)` | owner | marks closed; rows go by `sweepRoom` |
| `sweepRoom(name, n)` | anyone | removes up to `n` rows that are over: expired bans and mutes, expired and used-up links older than a day, the links and requests left in a room that went public, the member rows left in a room that went invite-only, rows of a closed room. Whoever sweeps gets the storage credit |

"Who invites" (one function of the service, `need_invite`): in a PUBLIC room nobody, the action is refused ("a
public room is joined by anybody"). In an INVITE-ONLY room, by `Room.invite`: 2, the owner alone; 1, the owner or
an admin with the INVITE right; 0 (any member), on chain the same as 1 (below, and 11.21).

**As built**, where the table above left something open or the build differs:
- `keeper` is given at `createRoom` and no action changes it afterwards (the table has none that does). Open
  decision 14.
- `setAdmin`: the admin must be an account of the network, must not be banned, and of a public room must be a
  member (the network's own room has no members: any account). An admin of a public room who leaves
  (`leaveRoom`) gives its row up with its membership; that is a `Resigned` entry of the log. In a private room an
  admin row stands by itself: the chain knows no members there.
- `handOver`: `to` must be an account of the network, must not be banned, and of a public room must be a member already. If `to` was an admin its row
  goes: the owner has none.
- `ban` also takes the banned account's ADMIN row (that is why only one who could remove the admin may ban it); a
  `mute` leaves the admin what it is. Nobody bans or mutes itself. A ban or mute of an account already banned or
  muted REPLACES the row (new reason, new end).
- `unban` and `unmute` take any row, one that has ended too.
- `setRequests`, `setInvite` and `setPrivate` refuse a call that changes nothing (so the log holds changes only).
- A PUBLIC ROOM IS JOINED BY ANYBODY, BY ITSELF. `joinRoom` makes the sender a member unless a ban binds it;
  there is no request, no approval and no link. `setRequests`, `setInvite`, `makeLink`, `revokeLink`,
  `joinByLink`, `approve`, `deny` and `admit` are all refused in a public room, whoever asks. ("Members add
  members" and `admit` by a member, which an earlier build had for public rooms, are gone: joining is
  self-service, so they had no job. Removing them was less than keeping them.) Slow mode, announcement mode and
  the other modes are about lines and are untouched.
- WHO MAY INVITE into an invite-only room, as built, per value of `Room.invite`:
  - 2, THE OWNER ONLY: links, requests and `admit` are the owner's alone; an admin with every right is refused
    ("in this room only the owner invites"). Checked on chain.
  - 1, THE OWNER AND ADMINS WITH THE INVITE RIGHT (a new room's): as the INVITE right always was. Checked on chain.
  - 0, ANY MEMBER: the chain keeps no member list of an invite-only room (11.3), so it cannot tell a member from
    a stranger and cannot check this. AS BUILT THE CHAIN ACCEPTS THE VALUE AND HOLDS EVERY ACCOUNT TO WHAT 1
    DOES: on chain, link rows and the answering of requests stay with the owner and the admins with the invite
    right. What the value changes is off chain: a plain member's device may pass the room's key on (sealed to
    the invited account, with a roster entry it signs), and the members' devices accept a roster entry authored
    by a plain member only while the room's `invite` is 0 (section 7). WHAT A STRANGER (an account that is
    neither the owner nor an admin with the invite right, whether or not it holds the room's key) CAN DO ON
    CHAIN UNDER 0: exactly what it can under 1 and 2. It cannot make or revoke a link row, cannot approve, deny
    or admit anybody's request, cannot turn requests on or off. It can ask to join if requests are on, come by a
    link whose key signed for it, withdraw its own request, and sweep rows that are over. So nothing a stranger
    does on chain adds anybody to the room or destroys somebody's pending request, under any of the three
    values. What is lost under 0: a member's invitation has no chain-kept limit, expiry or revocation (it is not
    a link row), and a member cannot make a chain link. Open decision 21.
  No action tells the chain who a member of an invite-only room is, and none needs to.
- `setInvite` is refused in a public room. The value is kept across `setPrivate` both ways.
- `setPrivate(false)` is refused while member rows of an earlier public time are left ("sweepRoom first"), so that
  nobody is a member again by an old row; the room then starts with its owner as the only member and with
  requests off. THE LINKS AND THE REQUESTS THAT WAIT WHEN A ROOM GOES PUBLIC stay as rows and are nothing: the
  switch walks no list (it could be long). No query shows them (`roomLinks`, `roomRequests` are empty for a public
  room, `standing.requested` is false), nobody comes by such a link, one who asked joins by itself like anybody
  (its request row goes with that), and `sweepRoom` removes them all, whatever their age, by anybody. So no row is
  stuck. `setPrivate(true)` adds one to `epoch` (the room needs a key from here on) and is refused while a link
  or a request of an earlier invite-only time is left ("sweepRoom first"), so that no old link opens the room again.
- `joinRoom` of an INVITE-ONLY room: with requests on it makes a plain request (approving it writes nothing but
  the log entry; the key travels sealed); with requests off it is refused: an invite-only room is joined by an
  invitation.
- `admit` is for who invites, like every other act of an invitation; never a plain account. It gives nobody the
  key and makes nobody a member: it removes the request. Decision 15.
- A link that is "over" for `sweepRoom` is one that is revoked, expired or used up AND was made more than a day
  ago. `makeLink` reads the room's link rows to count those in use: at most 64 rows, past which it asks for a sweep.
- `sweepRoom` of an open private room also removes the member rows left from when it was public; of an open public
  room, the links and requests left from when it was invite-only. Of a closed room
  it removes one kind after the other (members, admins, bans, mutes, links, requests, the log) and the room's own
  row last; until then `createRoom` refuses the name.
- `closeRoom` removes no row itself.
- The network's own room: section 9.
- NO KEYS ARE ASKED FOR. Chat has no key table any more (KEYS-DESIGN.md sections 0, 2, 4): an account's keys in
  Chat derive from the key roots it published (`key-roots`), which the clients read (`roots_of`), and the main
  line's `send` stores sealed bytes for any account named, roots or none. The rooms follow the same rule: the
  sender of `createRoom`, `joinRoom`, `joinByLink` and `admit` is asked for no key and no roots, and `keeper` is
  stored as given. An account with no roots is a member like any other to the chain; what cannot be sealed to it
  (a private room's key) waits on the devices, as a direct message to it does. The service's one function
  `can_chat` is gone. In its place, for the two cases where somebody ELSE names an account to a standing and no
  member row vouches for it (`setAdmin` of a private room or the network's own; `handOver`), the service asks
  Accounts whether the account exists (`an_account`: "no such account"), so that a room is not handed to a name
  that is nobody's. Open decision 20.

Signature check for `joinByLink`: ECDSA over **secp256k1**, the curve of the account key roots (KEYS-DESIGN.md).
An earlier draft said P-256, for no better reason than that Chat's stand-in message keys (suite 1) are P-256, which
they are only because browsers' WebCrypto has P-256 and no k1. That reason does not reach a link key: it is made
and used inside the client plugin (Rust in wasm, never WebCrypto) and checked by the service, so it uses the
network's curve, and the chain's own signature-verifying service can check it. No secret is ever sent in a
transaction, so a watcher of the transaction pool cannot take a link for itself: the signature names the joiner.

**As built.** What is signed is one definition, `chat_wire::link_join_digest(room, account)`: SHA-256 of the pssz of
`LinkJoin { domain: "chat room link", room, account }`. The signature is 64 bytes, r then s, s in the low half (a
high-s twin is refused). The CHAIN ID IS NOT IN IT, against the first draft: `joinByLink` is sent by the joiner
itself, so a signature carried to another chain lets in nobody but the account that asked for it, into a room of
the same name whose admins listed the same key; and reading the chain's id inside the action costs a read of the
whole status row.

The service checks it by CALLING `verify-k1::verifySys(digest, claim, signature)`, the chain's own secp256k1
service (libsecp256k1, already installed on every chain; Producers does the same for a candidate's key), with the
link's 33 bytes wrapped in the fixed DER head that service takes a key in (`chat_wire::link_key_spki`). Chosen over
linking a curve into Chat (k256 is in the workspace lock): no curve code in Chat's wasm, one implementation of the
check on the chain, and the low-s and encoding rules are the chain's. A wrong signature aborts the transaction
with that service's words, "signature invalid". The package now depends on `VerifyK1`.

MEASURED (chain test `a_link_lets_in_whoever_its_key_signed_for_and_nobody_else`, psitest on the build machine,
which was busy: the figures are wall-clock nanoseconds from the transaction trace, the only measure the harness
gives, and moved by a factor of two between runs): `verify-k1::verifySys` 28 to 65 µs; the whole `joinByLink`
action 75 to 165 µs beside 44 to 85 µs for a plain `joinRoom`; the CPU time the chain billed the transaction
(`cpu-limit::getCpuTime`) 0.25 to 0.42 ms beside 0.18 to 0.45 ms for the plain join's. So a link join costs about
one plain join more. It is not a figure in deterministic resource units: the chain bills measured time.

### The admin log
Every action above except `joinRoom`, `leaveRoom`, `sweepRoom` and a link join writes one `LogEntry` (actor, kind,
subject, a short detail such as the reason or the rights given). Queryable by pql, newest first, by room; a room
keeps the last 1024: the action that writes entry 1025 deletes the oldest (and is credited its storage). A table
and not history events, because queries are pql and a client must be able to rebuild "who had which right when"
(section 6) from it without an event index.

**As built.** `kind` is `chat_wire::log::Kind` (Created, Edited, Modes, Requests, Private, AdminSet, AdminRemoved,
Resigned, HandedOver, Banned, Unbanned, Muted, Unmuted, LinkMade, LinkRevoked, Approved, Denied, Admitted, Closed,
Invite: `setInvite`, detail `who=0|1|2`),
and each kind's detail has a fixed form, `word=number` fields and then free text, written beside the kind there
(for example `rights=14 <title>`, `until=<time or 0> epoch=<n> <reason>`, `announce=1 slow=30 defaults=11
timer=3600 keep=1:7 newcomer=1:50`): that is what the rebuild of section 6 reads. `init` and `createRoom` write
the first entry (Created). `admit` IS logged (it is an admin's act; the link join it answers is not). The 1,024
is the real constant, and the test fills it.

### Storage
Whoever writes a row pays for it; whoever deletes a row is credited it (unban, unmute, deny, approve, admit, leave,
revoke-then-sweep, sweep, the log's trim). Nothing is ever "refunded to the payer". Chain tests assert the
balance changes on both sides for each.

**As built.** This is the chain's own accounting and the service adds nothing to it: a transaction is settled
with its sender for the net of what its actions stored and freed. WHAT THE CHAIN TESTS OBSERVE is that settlement
(`TransactionTrace::storage_settled`: the bytes the transaction's actions added and removed, as `transact` gave
them to the resource service), per transaction, with whose transaction it was. They do NOT observe a token
balance: on the test chain no fuel is charged, and that a settled net moves the payer's balance is the resource
service's own tests' to prove. Billed bytes measured for a room named `lobby`: room 242, featured 67, member 133,
admin 156, ban 160, mute 156, link 212, request 138, a log entry 98 to 263.

## 4. Queries (pql, the query service)

`room(name)`, `rooms`, `featuredRooms`, `searchRooms(text)` (public rooms only), `roomAdmins(room)`,
`roomMembers(room)` (public), `roomBans(room)`, `roomMutes(room)`, `roomLinks(room)`, `roomRequests(room)`,
`roomLog(room, before)`, `myRooms(account)` (memberships, admin rows, ownerships, requests), and
`standing(room, account) -> { owner, rights, title, member, banned_until, ban_reason, muted_until, requested }`,
the one question a client or a relaying node asks before it believes a line.

Live events (as today, `chat-wire::events`): room changed, admin changed, member changed, ban changed, mute
changed, request changed, link changed. A private room's events carry the room and the kind only.

**As built.**
- The room argument is `name` everywhere. Every list is a connection of at most 50 rows a page (25 if not said).
- `rooms` and `searchRooms(prefix)` list PUBLIC rooms that are open (the network's own among them), by name;
  `searchRooms` matches the beginning of the NAME, not text of the title. Private rooms are looked at and left
  out, so a page can be short and still have a next one. `room(name)` answers a private room's row too: it is on
  chain.
- `standing` has one more field, `banned: bool`: `banned_until` alone could not tell "not banned" from "banned
  with no end". It is answered for the block it is read at: a ban or mute that has ended is not in it, though
  `roomBans` and `roomMutes` still list the row until it is swept. `member` is always false in a private room and
  in the network's own.
- `room` has `invite` (who may invite: 0, 1 or 2) beside `private` and `requests`. `private: true` is what a
  screen shows as "Invite-only".
- `roomLinks` and `roomRequests` are an invite-only room's: empty for a public room, whatever rows are left from
  an earlier time. `standing.requested` is true only in an invite-only room.
- `myRooms(user)` gives each room once with the user's standing in it, to the user only (as before).
- `roomLog(name, before, first)`: `before` is a `seq`; the next page is asked with the last `seq` of this one.
- `isBanned` is gone (it is `standing`).
- Events (indices 4 to 12): `RoomChanged` (the whole row; or `present` false, the one event of a closing, which
  is the name alone and is sent for a private room too), `RoomAdmin`, `RoomMember`, `RoomBan`, `RoomMute`,
  `RoomRequest`, `RoomLink`; for a private room, in place of each, `RoomHint { name, kind }`; and one that the
  draft did not have, `RoomStanding { name, account }`, sent to that account ALONE whenever what it is to a room
  changes (public or private), so its own devices ask `standing` and `myRooms` again. It replaces the earlier
  `RoomMembership`. A room that goes private says so with a hint.

## 5. Lines (off chain; pssz; in Chat's message schema, see MESSAGE-SCHEMA.md)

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

WHO MAY AUTHOR A ROSTER ENTRY THAT ADDS SOMEBODY is the room's `invite`, read from the chain at the entry's time
(as section 6 reads rights): 2, the owner; 1, the owner or an admin who held the INVITE right then; 0, any
account the roster already holds. A device refuses an entry whose author could not invite, and with it the
account it adds: that account may hold the key (whoever has a key can hand it on, and no design stops that), but
no honest device relays its lines or seals the next key to it. Under 0 this judgement is the ONLY check there is
of a member's invitation: the chain sees none of it (section 3, As built; 11.21).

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

**As built.** `init` (the package's postinstall, sender `chat`) makes it once: public, owner `chat`, title and
picture EMPTY, and `editRoom` keeps them empty (its description and accent are its own). Everybody is in it and
no row says so: `joinRoom`, `joinByLink` and `leaveRoom` refuse it, so it has no links and no requests
(`makeLink`, `setRequests` refuse too), no members on chain and no place in the featured order. It cannot be
closed, made private or handed over (handing over is refused pending 11.1). Its owner names admins (any
account), and they edit, ban, mute and set its modes like any room's.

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

From the build of step 1:

14. `keeper` cannot be changed after the room is made: which action should, and with which right.
15. DECIDED, and built: `admit` is for who invites, never a plain account (section 3, As built). "A member may
    admit" on chain needs member rows on chain, that is decisions 3 and 21.
16. DECIDED by the owner's ruling on membership: a public room has no links and no requests; anybody joins.
17. No cap on bans; 64 admins; 32 links in use. Whether any of these should be different.
18. The chain id is not in the link join's digest (section 3, As built).

From the merge with the main line (keys from roots, table retirement):

19. DECIDED: the rooms of the first registry (tables 5 to 8) are NOT carried into this one (section 2, As
    built). They are retired and swept; only the network's own room is made again, by `init`. No migration code.
20. DECIDED: the existence check is KEPT. The rooms ask Accounts whether an account named an admin or the new
    owner exists (section 3, As built).

From the owner's ruling on membership:

21. OPEN: "ANY MEMBER MAY INVITE" AGAINST 11.3. In an invite-only room the member list is not on chain, so the
    chain cannot check that an inviter is a member. Two ways, and what each costs:
    (i) AS BUILT. The member list stays off chain. The chain accepts `invite = 0` and enforces what it can: the
        ban, a link's signature, limit, expiry and revocation, and that link rows and the answering of requests
        are the owner's and the invite-right admins'. A member's invitation is the room's key passed on by that
        member's device and judged by the members' devices against the signed roster (section 7). Cost: the
        rule "any member, and only a member" is enforced by honest devices, not by the chain; a member's
        invitation has no chain-kept limit, expiry or revocation, and a member cannot make a chain link. A
        stranger can do nothing on chain it could not do under the other two values.
    (ii) The room's member list goes on chain when `invite = 0` is chosen (or for every invite-only room). Then
        the chain checks the inviter's member row, members make real links, and the chain counts members. Cost:
        who is in an invite-only room becomes public, which reverses the working default of 11.3 for those
        rooms, and every admission writes a row somebody pays for.
    Not decided here: (i) is built because it needs no reversal of 11.3. Choosing (ii) later adds rows and
    actions and takes none away.

## 12. Build order and what proves each step

1. **Service and queries.** Chain tests, one per edge: an admin without the right refused (each right); a moderator
   cannot name admins; an admin cannot give a right it lacks, nor touch a stronger admin; owner hand-over; ban and
   mute of the owner refused; expired ban and mute no longer bind and can be swept; link: expired, revoked, used
   up, wrong signature, signature for another account, all refused; requests approve/deny; private-room ban bumps
   the epoch; the log's entries and its trim; storage: payer and credited deleter for every row kind.
   NOTE: this changes the `Room`, `Member`, `Ban` rows and adds five tables. AS BUILT the registry is in tables
   9 to 17 and the first registry's numbers 5 to 8 are retired (section 2, As built, the table of numbers), so
   the package installs over a chain that holds rooms of the old shape: `setSchema` accepts the tables left out
   and the new numbers, under which nothing is stored; `init` makes the network's own room again; `cleanup`
   deletes the old rows. (Not proved by an install: chain tests only.)
2. **chat-core.** `RoomLine` and its bodies, sign and verify, the judgement of section 6 as one pure function of
   (line, standing at that time, room settings), the state-at-time rebuild from log entries, the link rule. Tests
   table-driven over every body kind and every refusal.
3. **Client plugin and screens.** Rooms landing (public rooms: name, branding, admins), the room, room info
   (members by role, permissions, bans, mutes, links, requests, log), the role editor; phone width per HIG; the
   honest sentences of section 6.
4. **Terminal view.** list rooms, show a room and its log, say a line.

Built so far: STEP 1, on the branch `claude/chat-rooms`: the service (`service/src/lib.rs`), the queries
(`query-service/src/lib.rs`), the shared limits, rights, log kinds, events and the link join's digest
(`wire/src/lib.rs`). It replaced the registry of DESIGN.md's stage G. Proved by chain tests only
(`service/src/rooms_tests.rs`, 27 tests; with the 23 of mail and `cleanup`, 50): it has been installed on no chain.

What the tests prove, one edge each: an admin without each right is refused that right's actions and with only
that right is refused all the others; a moderator names nobody; an admin gives no right it lacks and touches no
admin with a right it lacks, nor its own row; 64 admins at most; resign, and leaving as an admin; hand-over (the
old owner a plain member); ban and mute of the owner and of oneself refused, of an admin only by one who could
remove it; a ban takes the member row, the admin row and a waiting request; a ban or mute that has ended binds
nobody (the account joins) and anybody sweeps it; links: expired, revoked, used up, a wrong signature, the right
key's signature for another account or another room, a high-s twin, all refused, a good one accepted and counted;
32 links in use; a public room: a stranger joins by itself, a banned account is refused, no request row is ever
made, and links, requests and who-invites are refused there; an invite-only room's requests: a join waits,
approve, deny, withdraw; no member row ever, a link join is a link-marked request, admit, a ban bumps the epoch,
every event a hint; who may invite: only the owner sets it (an admin with every right cannot), and under each of
the three values who makes and revokes links, turns requests on and off, approves, denies and admits, and who is
refused, with a stranger changing nothing under any; invite-only and public again in both directions (the links
and requests left in a room that went public are shown to nobody, the one who asked joins by itself, anybody
sweeps the rest, and the room is not made invite-only again until they are gone); the log's
entry for every governing action and none for the others, read newest first; the log's trim at 1,024; the
network's own room and its protections; who pays and who is credited for every kind of row; closing and the name
free again; every query, `standing` in each state.

Not built: steps 2 to 4. The client plugin, the page and the terminal view know nothing of rooms yet.

FOR THE SCREENS (step 3), from the ruling on membership. A room is shown as one of two things, in these words:
"Public: anyone on <network> can join" or "Invite-only". The room settings screen has ONE control for who gets
in, "Who can invite", shown for an invite-only room, with three plain choices: "Any member", "Moderators and
owner" (the owner and the admins given the invite right; the choice a new room has), "Owner only". Only the owner
can change it (others see it, greyed). There is no "members add members" switch among the member permissions,
and a public room shows no links and no requests. Under "Any member" the screen says what is true: members
invite by passing the room's key on from their own device, and such an invitation cannot be limited or revoked
from here (11.21).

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
