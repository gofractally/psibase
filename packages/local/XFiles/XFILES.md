# x-files: a host's store of people's files

`x-files` is a node-local service every host runs. It is served at
`x-files.<the host's domain>`. It keeps, for each **(account, app)**:

- **blocks**: opaque bytes of at most 1 MiB, named by content id (CIDv1,
  sha2-256, codec raw or dag-pb: the profile `unixfs-v1-2025`, as `x-ipfs`
  and on-chain Files). A block is read only by the account that stored it;
- **a root**: the account's latest signed statement of what its tree is,
  with the host's counter-signature;
- **usage**: bytes and blocks kept, and each month's traffic, as a statement
  the host signs.

Everything a person stores is **sealed on the device by default** (below), so
a host holds bytes it cannot read. Nothing here is chain state.

Records are pssz; every record and every signed byte is defined once, in the
crate `wire/` (`xfiles_wire`), which the service and both clients (the Files
plugin, the Hosts plugin) link. The service is `service/` (Rust).

## Why not x-ipfs's store, and why not the node's login token

- `x-ipfs` is public by design: anyone reads any block for ever, nothing has
  an owner, nothing is deleted. A person's files need an owner, deletion and
  accounting, so `x-files` keeps its own files (the node's file store, under
  its own service name) and its own tables. The content-id profile is the
  same, so a block's id is the same in both.
- A node's login token is a JWT under that node's own key for that node's own
  domain, obtained with a transaction signed by the **account** key. Host B
  does not take host A's; a page on the network's domain cannot obtain B's;
  and an account-key signature should not go to another party's server.
  So `x-files` proves who asks with the account's **signing key in the app**
  (key roots, `app_sign`): the same key that signs root updates.

## The two-way binding, and "verified"

| | says | vouched for by |
|---|---|---|
| chain, `hosts` | account H claims domain D; H's key is K | H's transaction |
| node at `x-files.D` | "I am H" (`/whoami`) and a signature by K over a fresh challenge | D's certificate; the key |

A client shows a host as **verified**, and sends it anything at all, only
when: `hosts` has the claim (H, D) and a key K for H — **read from the
person's own network node, never from the host**; `/whoami` at D names H;
and `/challenge` at D returns K's signature over the client's fresh nonce, H,
D and the time. This is done on first contact and before every session.

Any number of accounts may claim a domain; only the one the node names, with
the key the node holds, verifies. An account's own site under the network's
root (`<account>.<root>`) is not a host: it is not in `hosts`' domains, and
nothing is sent to it.

## The version, and how this surface grows without replacing an install

**Every door a host and a client use is under `/v1/`** (`xfiles_wire::PATH`).
The doors of the node's owner (`/config`, `/unlock`, `/lock`, `/grace`,
`/relay-usage`) have no
version: they are between an operator and their own node.

Why the path and not a header: a later version is then served **beside**
this one by the same install (`/v2/...`), with `/v1` still answered as
written here, so no client and no operator is forced to move on one day; a
proxy in front of the node can route or limit by it; and a header of our
own on every read would cost a browser one extra request (a CORS
preflight) before each.

Three rules keep v1 itself open:

1. **`/v1/whoami` lists `features`** (`xfiles_wire::feature`): `blocks`,
   `roots`, `permissions`, `range`, `allowance`, `statement`, `account`, `envelope`, `write-bound`, and `ice`
   where the owner configured a relay. A client uses a door only if its word is
   listed. New doors come with new words; a word is never reused. Reserved
   and not served: `receipts`, `mirror`, `host-keys`, `charge`, `ticket`,
   `sealed-readers`, `trial`, `sponsored` (each said where it belongs
   below).
2. **Nothing here has shipped, so no record carries a slot for an older
   reader.** Every field of every record and of every row of the node is
   plain; a figure that may truly be absent (`balance`: this network has no
   deposits) is the only optional kind. Until the first release a change of
   a record or a row is a change of this version, made everywhere at once,
   and a node of before is set up again. From the first release on, a
   record grows only by optional fields at its end, and that rule is then
   written here with its test.
3. **What is signed is checked over the bytes that crossed**, never over a
   record read and written again; and every signature begins with a tag or
   context that names its record and version, so a new record can never be
   passed off as an old one.

What is frozen with this surface, because `x-files` reads it directly:
the rows of `hosts` (`HostTable`, `DomainTable`) and `key-roots`
(`RootsTable`) listed under "What this service reads". Those services may
add fields at the end of a row; they may not change or reorder what is
there, or every host's node stops verifying.

## Doors

`GET` and `POST` only; bodies and answers at most 1 MiB; no redirect; no
cookie is read or set. `OPTIONS` is answered for any path. Paths below are
written without the `/v1` they all begin with.

Every record below is answered as pssz (`application/octet-stream`). To
`Accept: application/json` the same record is answered as psio writes it in
JSON (bytes as hex): for a page that only shows it (a session's token, a
list of blocks, the numbers). Whatever is **signed** (`ChallengeAnswer`,
`RootAck`) is checked from the pssz bytes, by the client plugin.

### Open to anyone

| | body → answer |
|---|---|
| `GET /ping` | → 200, empty, `Cache-Control: no-store`. For measuring the round trip. Nothing is recorded. |
| `GET /whoami` | → `WhoAmI { version, account, domains, key, block, block_ms, features }`. `account` is "" until the node's owner sets it. Unsigned: believed only with the two checks above. |
| `POST /challenge` | `Challenge { nonce: 32 bytes, domain }` → `ChallengeAnswer { signed: { account, domain, time_ms, nonce, host_nonce: 16 bytes }, signature }`. Signature: the host key over `sha256("psibase/x-files/challenge/v1" ‖ len ‖ pssz(signed))`. Refused unless `domain` is the domain the request came to **and** the account claims it on chain. `host_nonce` is good for one session statement for 2 minutes. |
| `POST /session` | `SessionRequest { session: { host, domain, account, app, expires_ms, host_nonce }, signature }` → `SessionAnswer { token: 32 bytes, expires_ms, block, roots_version }`. |

**The session statement** is signed by the account's signing key in `app`
(`app_sign`, context `x-files.Session.v1`, digest `sha256(pssz(session))`).
The host checks, in this order: `host` and `domain` are itself and the domain
the request came to (a statement for host A is refused by host B, whoever
relays it); it has not expired and lasts at most one hour; the signature
verifies under the key derived from the account's **key roots read from the
chain at this node's head block, now** (`roots_version` and `block` say which);
and `host_nonce` is one this node gave, not older than two minutes, **which it
marks taken in the same step** (a statement seen twice is refused the second
time).

**What these two doors cost the host, since anybody may knock.**
`/challenge` reads the node's own rows, signs once and writes nothing to
disk: the nonce it gives is not kept anywhere. Its 16 bytes are the second it
was made (4), a random salt (4) and a tag (8) that only this host can make
(HMAC-SHA256 under a key from the host's secret, over the second, the salt
and the domain). The node signs at most 20 challenges a second for everybody
together, counted in its memory; beyond that it answers 429 with
`Retry-After: 1` and signs nothing. (Who floods it can make others wait a
second for a session; nobody can make it sign without end, and a session once
open needs no challenge for up to an hour.) `/session` checks in the order of
cost: the nonce's tag and age (one hash, no read), then that it was not taken
(one read), and only then derives the account's key and checks its
signature. A row is written only for a statement an account signed: the
taken nonce (kept two minutes; a few expired ones are cleared with each new
one, never a walk of the table) and the session. An account has at most 16
sessions open in one app; one more ends the oldest.

**When the host cannot answer** it says 503 with a header `X-Files-State`
(readable by a page: it is in `Access-Control-Expose-Headers`) and
`Retry-After: 10`. The words are `xfiles_wire::state`:

| `X-Files-State` | when | what the Files app says |
|---|---|---|
| `catching-up` | the node's head block is more than `MAX_LAG_MS` (60 s) older than the node's own clock: it cannot vouch for what the chain says now | "This host is catching up with the network. Try again shortly." |
| `not-set-up` | the node's owner has not said which host account it is | "This host is not set up yet." |
| `no-chain` | the node has no chain | the same |
| `over-allowance` (429) | what the account used this month costs more than it paid in advance plus what this host lets an account run up; the answer says the figures (`X-Files-Charge`, `X-Files-Grace`, and `X-Files-Balance` where the node reads deposits) | "You have used what this host allows before paying. Nothing is deleted." |
| `sign-in` (401, the read door) | the file is not one anyone may read, and no session was sent | "Sign in at this host to read this." |
| `not-listed` (404, the read door) | there is no file of that id that this signed-in reader may read (not there, or not for them: answered alike) | "This file is not shared with you." |
| `unknown-feature` (400) | the request uses something of a later version (`?t=` at the read door) | (a client that sent it falls back) |
| `too-often` (429) | relay credentials asked for more than 30 times in an hour | (nothing: the last ones are still good) |
| `no-relay` (404) | `GET /ice` at a host that runs no relay | (nothing: a host without a relay is a host) |

`/challenge`, `/session` and `POST /root` answer so. `/ping` always answers;
`/whoami` then names its account with no domains and `block` 0 (it proves nothing by itself: the challenge does); the doors
that need only a session already open still answer. A chain that has stopped therefore means no new
sessions and no root updates at any host, by design: a host that cannot see
the chain cannot know whose key is whose.
An account with no key roots is refused in words ("has published no key
roots"): it cannot use a host in v1.

### With `Authorization: Bearer <hex of the token>`

Everything below is about the session's own (account, app) and nothing else.

| | |
|---|---|
| `POST /block/<cid>` | the block's bytes → 201 stored, 200 stored already, 400 the bytes are not the id's, 413 over 1 MiB, 507 over the account's quota. |
| `GET /block/<cid>` | → the bytes, if this account stored it here; else 404. With `Range: bytes=a-b`, those bytes (206). 429 `over-allowance` when nothing is left (below). (The node sends the file itself.) |
| `POST /drop` | `SignedDrop { drop: { account, app, host, domain, sequence, cids, time_ms }, signature }` → `Dropped { blocks }`: THE ACCOUNT'S SIGNED ORDER that it no longer keeps these blocks (below). 403 where the signature is not the account's key in the app, or `time_ms` is more than five minutes from the host's clock; 409 where `sequence` is not the root the host holds now, and 409 where `time_ms` is not later than the last drop taken for the account in the app. There is no deleting on a session alone. A file goes when no account keeps it. |
| `GET /blocks[?after=<cid>]` | → `BlockList { blocks: [{ cid, size, read }], more }`, 1,000 at a time. |
| `POST /permission` | `SignedPermit { order: { account, app, host, domain, sequence, time_ms, permit: Permit { cids, read, readers } }, signature }` → `Permitted { blocks }`: who may read these files of the account's from now on (below). THE ACCOUNT'S SIGNED ORDER, taken within five minutes of its time; a session alone changes no permission. 409 where `sequence` is not the root the host holds now, and 409 where `time_ms` is not later than the last order taken for the account in the app: an order is taken once, and never after a later one. |
| `GET /statement[?period=YYYYMM]` | → `SignedStatement` (below). |
| `GET /statements` | → `Periods { periods }`: the months a statement can be asked for. |
| `GET /ice` | → `Ice { urls, username, credential, expires_ms, refresh_ms }` (below); 404 `no-relay` where the host runs none. |
| `GET /root` | → the stored `RootAck`, or 404. |
| `POST /root` | `RootUpdate { root, signature }` → `RootAck`; 409 if it is not the next. |
| `POST /as` | ONE REQUEST IN AN ENVELOPE (feature `envelope`), for a client that can say no header: a client plugin's request to an outside host carries none (`OUTSIDE-HOSTS.md`), so the session's token cannot ride in `Authorization` and a part cannot be asked with `Range`. Body: `Enveloped { token (32 bytes or none), method, path (a door under /v1, never /as), range, json, body }`; the token is never in an address. → always 200 with `EnvelopedAnswer { status, state, size, body }`: the door's own status, its `X-Files-State` word, for a part the whole's size, and the door's own answer. Answered exactly as the request itself would be. The platform caps such an exchange at 1 MiB each way, so through an envelope a block is at most 1 MiB less the envelope (keep blocks to 1,040,000 bytes). |
| `GET /account` | → `AccountUse { account, apps: [AppUse { app, bytes, blocks, period, bytes_in, bytes_out, public_out, relay_bytes, requests, byte_ms, charge }], storage_price, net_price, quota, owed, grace, balance, unlimited, block }`: THE ACCOUNT AT THIS HOST IN EVERY APP (at most 64), answered to a session of ANY of the account's apps (feature `account`), so that one page shows all an account uses here. It names the apps the account uses at this host and their totals, and no file of any: an app the person opened a session with learns that much about the others. Not signed. |
| `GET /stats` | → `Stats { account, app, bytes, blocks, files, root, storage_price, net_price, cpu_price, credit_limit, period, bytes_in, bytes_out, requests, byte_ms, block, quota, charge, public_out, relay_bytes, balance, owed }`. What is left before reads stop is `balance + grace - owed` (`owed`: all the account has used at the host, in every app and month, that the host has not drawn for). Prices are the host's row on chain; `storage_price` is per GB for thirty days. Not signed: for showing. The signed word is the statement. |

### Large files: in pieces, resumed, and read in part

A file is its blocks (1 MiB each). **Uploading in pieces with resume is the
protocol itself**: each block is one request; a block sent again is answered
"stored already"; `GET /blocks` says what is there, so a client that was cut
off sends only what is missing. Nothing about an upload is kept by the host
between requests. **Reading in part**: every read takes `Range`; a sealed
file is read part by part by its client (a part is one block: the client
asks for the blocks its range falls in and opens those).

### Who may read a file: three levels, set by its owner

Every block an account keeps here has a read permission, one of three
(`xfiles_wire::read`; the numbers are stored and sent and do not change):

| level | who reads | who pays for a read by somebody else |
|---|---|---|
| 1 `PUBLIC` | anyone, with no sign-in | **the owner** (`public_out`), whether the reader is signed in or not. Marking a file public is accepting that charge. |
| 2 `SIGNED_IN` | anyone signed in at this host, in any app | the reader (`bytes_out`) |
| 3 `LIST` | the owner, and the accounts on the file's list, signed in **in the file's app** | the reader (`bytes_out`) |

**Every block is stored at level 3 with an empty list: the owner alone.**
That is what a sealed file is and stays. The owner changes it, and changes
it back, with `POST /permission`: a signed `Permit { cids, read, readers }` (up to
1,000 ids; `readers` only at level 3, at most 64 accounts, the whole list
each time, replacing the one before; the owner need not be on it).

**An old permission played again restores nothing.** Each list replaces
the one before, so an order that put a reader ON a list, sent again after
the order that took the reader off, would put the reader back. Whatever
holds a session of the account (a page) has seen both orders go by and
could send the first again. So the order names the root it was signed at
(`sequence`, as a drop does: refused once the root has moved), and the
host keeps the `time_ms` of the last order it took for the account in the
app (`PermitSeen`, one row of 24 bytes) and takes only a later one. The
plugin signs each order later than the one before it, whatever the clock
says.

**Nor does an old drop.** A signed drop sent again while the root has not
moved would delete a block of the same content stored since. The host
keeps the `time_ms` of the last drop it took for the account in the app
(`DropSeen`) and takes only a later one (409), and takes none signed more
than five minutes from its own clock (403).

*What this costs.* Two devices of one account whose clocks differ: an
order signed on the slower one within that difference after the faster
one's order is refused (409) and is signed again. Clocks kept by the
network differ by well under a second, so it is rare; a counter the host
hands out would end it and is not built.

*That the reader pays at levels 2 and 3 is our reading of the rule ("there
is a user, so the user is billed"). It is decided in one line,
`xfiles_wire::read::reader_pays`.*

**A page that lets a person mark a file public says, at that moment:
"Anyone can read this, and you pay for their reads."**

They are read at

`GET /read/<account>/<app>/<content id>[?type=<content type>]`

with the reader's session (`Authorization`) or, for a public file, with
nothing.

- a **raw** id: that block (whole, or the `Range` asked for);
- a **file's** id (the dag-pb top block of `unixfs-v1-2025`, up to 1,024
  blocks, 1 GiB): the bytes of the file. **The file's permission is its top
  block's**: its parts are the owner's own blocks, read through the file,
  and need no permission of their own (by their own ids they are read as
  their own permission says). `Range: bytes=a-b` is answered with 206 and
  the bytes from `a` **as far as the block they begin in goes**; the reader
  asks again from where that ended, as a media player does by itself. A
  file of several blocks asked for with no `Range` is answered 400 with
  `X-Files-Size` (see "What the node itself limits").
- `type` may be one of a short list of media types (video, audio, images,
  `text/plain`, `text/vtt`, pdf); anything else, and the default, is
  `application/octet-stream`. Never `text/html`, never a script or a
  stylesheet. Every answer carries `X-Content-Type-Options: nosniff`,
  `Content-Security-Policy: sandbox; default-src 'none'`,
  `Cross-Origin-Resource-Policy: cross-origin` and `Referrer-Policy:
  no-referrer`: whatever the bytes are, a browser shows them and never runs
  them, on any page. `Cache-Control` is `public` only for a public file.
- **Refused**: no session and the file is not public → 401 `sign-in`;
  signed in and not allowed → 404 `not-listed`. A file that is not there is
  answered exactly as one the reader may not read, so this door tells
  nobody what an account keeps. The owner of a public file has nothing
  left → 429 `over-allowance`, for every reader: that is the owner's
  exposure and the owner's to mend.

**The read level and sealing are two separate things, and a page states
them separately.** The level says who the host answers; sealed or not says
who could read the bytes. In v1 a file shared at any level is NOT SEALED
(not encrypted). The owner's words for such a file: "files are not
encrypted, the host can read it if they run modified software. Conforming
software does not disclose... If the network is open for anyone to mirror
then the data may leak". So: a conforming host answers an unsealed file
only to who the owner said, but nothing in the bytes stops the host (or,
for a file kept on the network, its node operators and anyone allowed to
mirror it) from reading it. A page that lets a person share a file says
both at that moment: who may fetch it (the level), and that it is not
encrypted and the host could read it. A page refuses to open a SEALED file to anybody
else (they could not open it). Sealing a file to each listed reader (its
content key boxed to each reader's own key, with `seal_keys`) needs nothing
new from the host, only from clients, and is reserved as `sealed-readers`.

**Playing a file that is not public in a plain `<video src>`** needs the
reader's session, which a `src` cannot carry. Until the reserved `ticket`
(a signed-in reader's own short-lived address for one file; `?t=` at this
door is refused as `unknown-feature` today) a page reads such a file with
its own requests (`HostStore.readOf`) and hands the bytes to the player. A
public file plays from its address as it is.

There is no list of an account's readable files at the host: an app
publishes ids where it wants them found.

### What is counted, for whom, and what bounds it

For each (account, app) and calendar month (UTC): `bytes_in` (what it
stored), `bytes_out` (what it read: its own files, and others' at levels 2
and 3), `public_out` (what anybody else read of its public files),
`relay_bytes`, `requests`, and storage as byte-milliseconds. The month's
`charge` is those at the host's prices on chain (`charge_of`, below).

**There is one bound, and it is money**: what the account has paid this
host in advance and the host has not drawn (`balance`: its deposit on
chain), plus what the host lets it run up before paying (`grace`), against
what it has used and the host has not drawn for (`owed`).

- `balance` is the row of the deposit's address in the token ledger
  (`{trustee: hosts, beneficiary: <account>, kind 16, tag: <host>}` in the
  network's token; `Hosts/DESIGN.md`, part A), which the node reads itself
  at the head block. It is per ACCOUNT and host, for all the account's apps.
- `grace` is **`credit_limit` in the host's own listing on chain**: one
  figure of the host's, stated where everyone reads it. The node's
  administrator may set another for single accounts (`/grace`, below): a
  figure of its own, 0, or no limit at all.
- `owed` **does not start again with a month**: it is every month's charge
  that is over, in every app (written down when the month is closed), plus
  the months still open at the host's prices now, less all the host has
  drawn on chain (`hosts` `ClaimedTable`).

While `owed > balance + grace`, reads (the account's own, and everybody's of
its public files) and relay credentials are refused with 429
`over-allowance`, carrying `X-Files-Owed`, `X-Files-Grace` and
`X-Files-Balance`. Storing (within `quota`), deleting, root updates,
permissions and statements are never refused for it, and **nothing is ever
deleted for it**. This is also what bounds what a public file can cost its
owner: there is no separate cap. An account the administrator carries
(`unlimited`) is never refused; it is counted, and has statements, all the
same. A host draws only what was deposited: what it lets an account use
beyond that is its own risk. A host whose prices are zero never refuses
for this; its `quota` still holds. On a network where deposits are not set
up (`hosts` has no token), `balance` is absent and an account has the
`grace` and no more.

`Stats` says `charge` (this month, this app), `owed`, `balance`, `grace`,
`unlimited`; the signed statement says `owed`, `balance`, `grace`,
`unlimited` as they were when it was made. What is left is `balance + grace
- owed`.

### The statement: the host's signed word on a month

`SignedStatement { statement, host_signature }`, the host key over
`sha256("psibase/x-files/statement/v1" ‖ len ‖ pssz(statement))` (as its
other signatures).
`Statement { host, domain, account, app, period, closed, time_ms, bytes,
blocks, byte_ms, bytes_in, bytes_out, public_out, relay_bytes, requests,
storage_price, net_price, cpu_price, block, charge, root_sequence,
root_hash, grace, balance, unlimited, owed }` (the last four: optional,
at the end; what bounds the account, above, as it was when the statement
was made).

- The present month is made when asked (`closed: false`). A month that is
  over is written down once, when the account's row is next touched after
  it ended, with the prices of the host's row on chain at that moment, and
  never changes (`closed: true`). Storage is counted in each month for
  exactly the time it was there, also through months in which the account
  asked nothing (`wire/src/tests.rs`,
  `what_is_stored_is_counted_in_each_month_…`).
- `charge` is `xfiles_wire::charge_of`: `byte_ms × storage_price / (1 GB ×
  30 days)` plus `(bytes_in + bytes_out + public_out + relay_bytes) ×
  net_price / 1 GB`, each rounded down. `cpu_price` is in the statement and
  not charged: v1 does not measure that time.
- **What the account can check**: the signature against the key on chain;
  that the charge is what the statement's own numbers give (a client refuses
  a statement whose charge is not, signature or no); the prices against the
  chain at `block`; `root_sequence` and `root_hash` against its own last
  countersigned root; `bytes`, `byte_ms`, `bytes_in`, `bytes_out` against
  what its own client stored and read. **What it cannot check**:
  `public_out` and `relay_bytes` are the host's own count.
- **A host draws on the account's deposit by a claim on chain**
  (`hosts.claim(account, app, period, amount, statement)`), naming the month
  and `statement_digest` of the statement it signed. The chain does not see
  the statement and checks no amount against it: the account, which holds
  the statement, compares, and so can anyone it shows it to. See
  `Hosts/DESIGN.md`, part A.

### The relay (STUN/TURN), where a host runs one

A host may run a relay beside the node for calls between people (psinode
itself has no UDP: the relay is its own process, the operator's). A host
that runs none is a host like any other.

`GET /ice` (with a session) answers the standard shape a browser's
`RTCPeerConnection` takes: `urls`, `username`, `credential`, and when the
credential ends. **It is one source of such servers for a client, never the
only one**: a client adds these to whatever the person configured
themselves (their own or a public STUN/TURN server), and a call works
without this door.

- The credential is the TURN servers' standard shared-secret one:
  `username = <unix time it ends>:<account>.<app>`, `credential =
  base64(HMAC-SHA1(secret, username))`, good for one hour
  (`refresh_ms`: ask again ten minutes before the end; a call that is
  already connected is not cut when its credential ends, only new
  allocations need a fresh one). The relay checks it with the same secret
  and needs no list of accounts and nothing from the chain.
- At most 30 credentials an hour for one account in one app (429
  `too-often`); none when the account has nothing left (429
  `over-allowance`).
- What the relay carried is counted into the account's `relay_bytes` by
  `POST /relay-usage` (the node's owner's door): one entry for each relay
  session that ended, `{id, username, bytes}`, each counted once (a report
  sent again adds nothing; ids are remembered 40 days). The relay's log of
  ended sessions is where an operator's script reads them.


**The root update**: `Root { account, app, host, domain, root (a content id,
or empty), sequence, bytes, files, time_ms, previous }`, signed by the account
(context `x-files.Root.v1`). `sequence` is the last one plus one (1 first);
`previous` is `sha256(pssz(last Root))` (zeros first). The host checks that,
the signature, and that the root's block is stored; then answers
`RootAck { root, signature, host_time_ms, host_bytes, host_signature }`, its
key over `sha256("psibase/x-files/root-ack/v1" ‖ pssz(root) ‖ signature ‖
host_time_ms ‖ host_bytes)`. The client verifies it against the key on chain;
and verifies **both** signatures on any root it reads back. So neither the
host nor anybody between can hand back a root the account did not sign, or
claim an update was taken that was not. This pair is the hook for receipts
(`packages/user/Hosts/DESIGN.md`, part A).

### Who can configure a host

**Whoever can open the node's own UNIX socket, and nobody else.** The
operator's doors (`/config`, `/unlock`, `/lock`, `/grace`, `/relay-usage`)
are answered only for a request that arrived on that socket: the service
reads the socket's own row and refuses anything that came over TCP, whatever
it carries. Loopback is not the operator, nor is an admin sign-in, an admin
token, a chain admin account or basic auth (`x-admin`'s `checkAuth` admits
all of those for its own doors; it is asked here too, after the socket, and
it is what refuses a request a proxy on the socket passes on from another
address). So who the operator is, is decided by the permissions of the socket
file, on every kind of node.

No page is answered at these doors: a request that names an `Origin` is
refused, a page's `OPTIONS` is refused, no answer carries an
`Access-Control-` header, and what is posted must be `application/json`.

Whoever configures it cannot read the host's key (no door returns a
secret), and naming another account gains nothing without that account's
`setKey` on chain; it can stop the host from being verified.

### The host's key belongs to the node's vault, not to this service

**The owner's rule:** every node-local service uses the node's vault, which
the administrator's passkey unlocks; a service that gets a private key from
anywhere else is doing it wrong. So `x-files` holds no private key and no raw
secret. Everything it does with one goes through five functions and nothing
else (`service::vault` in `service/src/lib.rs`):

| function | label | used for |
|---|---|---|
| `locked()` | | whether the vault is open: a locked host answers what needs no secret and refuses the rest |
| `public_key(label)` | `x-files.host` | the key the host publishes on chain (`hosts.setKey`) and shows at `/whoami` |
| `sign(label, statement)` | `x-files.host` | secp256k1, r‖s with low s, over one of THREE kinds of statement and nothing else: the answer to a challenge (`ChallengeSigned`), the counter-signature of a root update (`RootAck`), a month's statement (`Statement`). Each has its own tag in what is hashed |
| `mac(label, bytes)` | `x-files.nonce` | HMAC-SHA256: the tag in the host's nonce (so a challenge costs no row) |
| `mac_sha1(label, bytes)` | `x-files.relay` | HMAC-SHA1 of a relay user name: the relay credential (the relay scheme's own hash). The one secret that cannot only be derived, since the relay is configured with the same one |

**The node has no vault yet.** Behind those five functions today is a
STAND-IN, marked as such in the code: a row in the node's *session* database
(memory only; gone when the node exits, never on its disk), which the
operator fills at `POST /unlock {"secret": "<32 bytes, hex>", "relay_secret":
"<the relay's shared secret>" (if it runs one)}` → `{key, locked: false}` and
empties at `POST /lock`. It is not a second way kept beside the vault: **the
day the node's vault offers `sign`, `mac`, `public_key` and `locked` to a
local service, the stand-in, its row (`Held`) and the doors `/unlock` and
`/lock` are deleted, and the five functions call the vault.** Nothing else of
this service or of what crosses to a client changes. No scheme for where the
32 bytes are kept between starts is made here: that is the vault's.

What holds with the stand-in and will hold with the vault:

- A copy of the node's data directory holds the host's **public** key and
  nothing that signs.
- **After every start the node is locked** until it is unlocked. A locked
  node answers `/ping`, `/whoami`, and for sessions already open the reads
  and writes of blocks; it refuses what needs a secret (`/challenge`,
  `/session`, `POST /root`, `/statement`, `/ice`) with 503 and
  `X-Files-State: locked`. So no new session opens and no root moves until it
  is unlocked.
- The node remembers the public half of the key it was first given and
  afterwards refuses another (403), unless the operator says the host
  changes its key (`"replace": true`; the operator then publishes the new
  key on chain with `hosts.setKey`).

### The node's owner

`POST /config {"account": "<host account>", "quota": <bytes kept per account
and app; 1 GiB if never set>, "relay": ["stun:…", "turn:…", "turns:…"]}`
(all but `account` optional; `"relay": []` ends the relay) → `{account, key,
quota, relay, locked}`; `GET /config` the same. `key` is the public key, as
last unlocked. (What an account may use before paying is not set here: it is
`credit_limit` in the host's listing.) The relay's secret is given with the
host's key at `/unlock`; no door answers either.

`/grace` (the same door-keeper): what single accounts may run up, where
that is not the host's `credit_limit`. `GET` → `{default, accounts: [{account,
grace} | {account, unlimited: true}]}`. `POST {"account": "<name>", "grace":
<figure>}`, `{"account": …, "unlimited": true}`, or `{"account": …}` alone
(back to the host's figure). An account in every app it uses, whichever it
is: a person, or an app's own account, which pays for what it lets everyone
read.

`POST /relay-usage {"entries": [{"id", "username", "bytes"}]}` →
`{counted, counted_before, not_ours}`.

## Storing is bound as reading is (feature `write-bound`)

`POST /block/<cid>` is refused with 429 `over-allowance` (the same
headers) while `owed > balance + grace`, for a block the account keeps
already as for a new one (sending it again is traffic the host carries); an
account the administrator carries is never refused. Deleting, root updates,
permissions and statements do not stop. A client asks `GET /stats` (`owed`, `grace`, `balance`, `quota`,
`bytes`) BEFORE it writes and says "full" in its own words.

**Nothing is deleted for not paying (decided for this version).** Over the
allowance storing is refused and everything else goes on: reads, deletes,
root moves, permissions, statements. There is no time limit.

*Proposed next step, not built:* removal as a host's explicit, signed,
dated act. The host publishes a notice on chain naming the account and a
date at least N days out (N a setting of the network; 30 proposed); the
account's clients show it; only after that date may the host drop that
account's pins. No silent and no immediate deletion: a host cannot tell an
account that has left from one whose deposit is late, and deletion is the
one thing here that cannot be undone. What the removal frees is credited
to whoever deletes, as everywhere on the network.

## What an app's page may ask of its plugin, and what the plugin's own code may do

Two different callers reach the shared crate (`xfiles-client`), and THE
DIFFERENCE IS STRUCTURAL, not a setting either could change:

- **A page** reaches only the eleven methods `hosts_handler!` exports
  (`xfiles_client::page`). The gate is built in and is not the exporting
  app's choice: the app's OWN page, on a chain of calls that page started;
  another app's page or plugin, the host, a call with no page: refused,
  each method, before anything is read or made. This is the surface of
  **Files** acting on the person's own files.
- **An app's own plugin code** (Chat's history, Mail's attachments) links
  the crate and calls its Rust functions (`store`, `logs`, `files`,
  `sign_drop`, `sign_permit`, `host_root`). No page reaches them: a page
  reaches only what that app's plugin chooses to export as its own
  methods. They ask the person nothing: the person already pressed in
  that app (deleted a message, left a chat), and a log that rewrites and
  drops its own segments is the app's logic.

| Page method | Takes from the page | Checks | Signs / returns | Asks the person |
|---|---|---|---|---|
| `host_hello(domain)` | a domain | shape | a challenge with the plugin's nonce (2 minutes) | no |
| `host_listed(domain)` | a domain | shape | the accounts that claim it in the Hosts registry | no |
| `host_open(domain, answer)` | the node's answer | the nonce, once; the registry row of the account the node names lists the domain; the answer is signed by the key in that row | signs `Session` (30 minutes, this host, this app) | no |
| `host_seen(domain, sent, ack)` | the host's answer for a root | both signatures; not older than the device has seen (`went-back`); `ack` empty ("no root here") only where the device never saw one | a verdict; remembers the sequence | no |
| `seal_keys(count)` | a count (1..256) | | fresh content keys with their boxes | no |
| `open_keys([sealed])` | ONE box | one a call | that file's content key | after 120 keys in ten minutes, once (below) |
| `tree_open(block)` | a block | it is this account's list | the list of files | no |
| `tree_root(domain, last, tree, files)` | the new list; the host's last answer and the block of the list it names | `last` (both signatures, not stale); `tree` is the very block it names; the plugin OPENS THE OLD LIST ITSELF | seals the new list, signs `Root` for the block IT made | where a file that was kept is no longer kept (deleted, or replaced by other content): names the files and the host |
| `drop_body(domain, last, tree, cids)` | block ids | as above; NONE of the ids is a part of a listed file, a listed file's own id, or the list | signs `Drop` at the root it checked | no (it drops nothing the list names) |
| `permit_body(domain, last, tree, path, read, readers)` | a path of the list, a level, accounts | as above; the file is in the list; the id is the plugin's own reading of it | signs `PermitOrder` | for "anyone, the owner pays": names the file, the host, and that the person pays for every read |
| `host_statement(domain, body)` | a host's statement | the host's signature; its own numbers | the numbers | no |

The questions are `host::ask`: drawn by the client (the supervisor, the
dock, the terminal), never by the page, with the plugin's words.

**What a Files page that runs hostile code can and cannot do** (a preview
that runs script; it IS the own page, so the gate passes). It can read
the list, open the files the person could open (a key a file: see the
number below), store new files, add to the list, and move a file to
another name. It cannot, without the person pressing a question it did
not draw: stop keeping a file (the plugin sees that the new list lost
it), delete a kept file's blocks at the host (the host takes only a
signed order, and the plugin signs none for a listed block), make a file
public at the person's cost, or pass an old root to do any of those
(`stale`). It cannot get a root signed for a block of its choosing: it
hands a list and the plugin seals it. What still leaves the page, if it
may talk to anybody, are the bytes it could read: that is the page's
allowed destinations (`Who may call a host`).

**Why 120 keys in ten minutes** (`page::OPEN_FREELY`). A folder shown
with thumbnails opens one key for each file shown, and two full screens
of them are well under 120: looking around asks nothing. A bulk action
over more files asks ONCE, and "Go on" holds for ten minutes however many
files the action opens. It does not stop hostile code in the page from
reading files; it keeps it from taking every key at once without a
question the person did not cause.

**What a page of another app can cause** (an app whose plugin uses the
Rust store for its own space, with no page methods of this crate
exported): ONLY WHAT THAT APP'S PLUGIN EXPOSES AS ITS OWN METHODS. If
Chat's plugin exports "delete this message", a Chat page that runs
hostile code can delete messages, as it could without a host; it holds
no session token, no content key and no signing call, and cannot name a
block, a root or a permission.

**Two devices and a drop.** A `Drop` is signed at the root sequence the
signer looked at, and the host takes it only while that is its root.
After another device moved the root the host answers 409 and drops
nothing; the client reads the root again, takes out of what waits
whatever the new root names, and signs anew. THE HOST NEVER WORKS OUT
"what is unnamed now": it cannot read the list.

## Many writers, logs for each device, and what a host sees

NOTHING HERE IS NEW AT THE HOST, AND NO FROZEN LAYOUT CHANGES. It is how
clients use the two things a host gives an (account, app): blocks by
content id, and ONE root moved by compare-and-swap (`sequence` = last + 1,
`previous` = the last's digest; anything else is 409). The root and its
block are PER (ACCOUNT, APP): an app's root names that app's own top
block and nothing of another app's. Files' top block is its sealed tree
(`Tree`); an app with its own layout (Chat's history) makes its own top
block THE ROOT and re-seals nothing of Files'. Such an app's blocks are
not "a folder in Files": they are that app's space at the host, which
Files can show the size of (`GET /account`) and not the content.

**Moving the root with two writers** (`xfiles-client`, `store`; the
TypeScript store does the same for Files' tree): a writer that is refused
(409) reads the root again, MERGES, and asks again, at most 6 times with a
short random wait. The merge:

- Files' tree: PER PATH, THE LAST WRITER HOLDS. A change is "this path is
  now this file" or "this path is gone", applied to the tree as it is at
  the host when the change is written; every other path is kept as the
  other writer left it. Two devices replacing the same path: the one
  whose root move is taken last holds, the other's parts are deleted.
- Logs (below): A UNION. A log's closed segments only ever grow; of two
  lists one is the beginning of the other or the merge is refused
  (`regressed`); so with its sealed tails, until they are merged into a
  closed segment (then the log with more closed segments is the later, and
  must hold every record of the other); the open segment is its own device's; the app's one
  extra entry (a snapshot) is chosen by a rule the app supplies.

**Logs for each device** (`xfiles-client`, `logs`; the layout is
`Manifest`, pssz, in that crate, and it is the app's top block):
`{ version, logs: [{ device, closed: [segments], tails: [segments], open:
block id or none, open_records }], extra: bytes }`, a segment being
`{ block id, records }`. A device appends only to its own log. A log's
records lie, in order, in its closed segments, then its sealed tails, then
its open segment.

- The OPEN segment is one block, stored again under a new content id as it
  grows. IT IS KEPT SMALL (`logs::TAIL_AT`, 16 KiB of records, the one
  place that says so), because it is sent whole at every append and the
  person pays the host for those bytes.
- At that size it is SEALED AS IT IS: the block just stored becomes a
  `tail`, nothing is written again, and the next append begins a new one.
- When a log has a closed segment's worth of sealed tails (the size the
  app gives; Chat: 256 KiB, so sixteen), `Logs::merge` makes ONE closed
  segment of them: their records are read back, written once as one block,
  and the root moved to a manifest that names it in their stead. ONE
  REWRITE FOR EVERY 256 KiB, AND NOT WHEN THE PERSON SENDS: the app calls
  `merge` when it opens or is idle. An app that never does is not left
  with tails without end: at four segments' worth an append merges the
  oldest itself.
- Closed segments never change, and a log's closed list only grows.

THE APP SEALS: the library is handed bytes and hands them back; it has no
key for an app's blocks and does not look into them. It gives the app each
block's place to bind into the seal: `log | device | the number of the
segment's first record`, which is the same for a segment while it is open,
when it is sealed, and when the tails before it are merged. An append is:
the open segment's new block, the manifest, the root. Blocks no manifest
names any more (the open segment's earlier copies, merged tails, a
replaced snapshot) are deleted after the root move that drops them, by the
account's signed order (`POST /drop`). A log does not sign an order at
every append: superseded blocks wait until 16 of them do (eight appends)
or a closed segment is written, so up to that many blocks cost room
meanwhile, and their room comes back when the order is taken.

*A merge that stops.* Before the root moves: nothing changed; the block it
stored is the very block the next try stores, and is dropped with the
tails if never named. After the root moved and before the drop (the
device goes away): the log is merged and read whole; the sixteen old
tails and the top block before stay at the host, unnamed, costing room,
until something drops them. NOTHING DOES TODAY: what waits to be dropped
is in the device's memory only. (The same holds for the open segment's
superseded copies of a device that goes away.) A sweep of an app's unnamed
blocks at open (`GET /blocks` against what the manifest names) would end
it and is not built: it is designed in "The sweep of blocks no root
names", below.

*Why not append at an offset.* The cheaper design for the person is a host
door that takes "the root before, and these bytes added to this block":
an append would send its own bytes and nothing again. It was not chosen
now because it is a new host operation with a new thing for the host to
get wrong: a block is its content id today, checked by anybody; a block
grown in place has an id only its whole content gives, so the host must
rehash (or keep a running hash state, per open block, across restarts),
the client must still be able to check the result without the bytes, the
two-writer rule and the drop rule must cover a block that changes, and
the statement must count it. Small tails cost about 9 KB an append in
place of 125 KB with no change at the host. Append at an offset is the
later option, if 9 KB an append proves too much.

**Memory against going back**: THE PLUGIN remembers, on the device (its
own persistent table `XFilesRootSeen`, for the account and the host; the
app is the plugin's), the highest root sequence it has seen the host
hold. A host that then answers an older root, or "you keep nothing here",
is refused with the typed state `went-back`, and NO ROOT IS SIGNED on top
of that: in particular never a second "first" root. A caller that merely
holds an older root than the device has seen (another tab, another store)
is told `stale` and reads again. An app's logs keep, beside it, each
log's closed segments and sealed tails (`logs::Memory`, the app's row): a
log that lost a closed segment, a sealed tail, or records in a merge is
`went-back` too. A NEW device has no memory: a host
can hand it an older root the account did sign. Stated, not solved.

**What a host sees, plainly.** For each block: its size, when it was
stored, read and deleted, and from which address; that the (account, app)
wrote it. For a log: that one block is replaced by a slightly larger one
at each append (so THE TIMES AND THE SIZES OF APPENDS, and so roughly the
rhythm of a conversation, unless the app pads and batches), how many
closed segments there are and when each closed, how many devices write
(one growing block each), and each root move. It never sees a record, a
name, or which blocks belong together beyond what timing says. Padding
is the app's (Chat pads to a ladder and fills a closed segment).

**The cost of an append** is in `Trying it`, measured.

## What this service reads and writes on the node

For the node's owners to review. It is flagged `isPrivileged`, for three
things: the node's file store, the clock and random bytes, and the chain reads
below.

**Chain rows, read only, at the head block, by opening the table itself**
(`KvHandle::open_direct(DbId::Service, …, Read)`; the `db` service lets a
service read only its own rows, so this does not go through it). Never a
copy kept from an earlier request.

| service | table | key | why |
|---|---|---|---|
| native | status row | (the one row) | chain id; head block number and time (the lag check) |
| `hosts` | `HostTable` (0) | the configured host account | that the account is registered; its published key, for `/whoami` |
| `hosts` | `DomainTable` (1) | (the configured host account, …) range | the domains it claims: `/whoami`, and which domain a challenge may be signed for |
| `key-roots` | `RootsTable` | the account of the session or root update | the signing root, from which the key for the app is derived; its version |
| `hosts` | `ConfigTable` (8) | (the one row) | the token deposits are in |
| `hosts` | `ClaimedTable` (10) | (the configured host account, the account) | all this host has drawn from the account: what it still owes |
| `tokens` | address rows (3) | `tokens::address_key(token, {hosts, account, 16, host})` | the account's deposit with this host: `tokens::AddressRow.amount` |
| `hosts` | `NoticeTable` (11) | (the account, the configured host account) | a notice the account gave: what it frees is not counted as paid in advance |

It calls one service: `x-admin.checkAuth`, for the operator's doors. It sends no
transaction and writes nothing to the chain.

**Node-local rows (subjective database, this service's own):** its config
(host account, quota, the host's PUBLIC key, the relay's addresses; no secret), the nonces taken in the last
two minutes, open sessions (token hash, account, app, expiry, when opened), which blocks each account and app pins,
each stored block's size, pin count and whether its file is being removed, each account and app's usage, its
last root with both signatures, each closed month, what each account's
closed months cost in all, and the administrator's figures for single
accounts.

**Node files:** one per stored block, named by its content id, in the node's
file store (`fileAppend`/`fileCommit`/`fileRead`/`fileRemove`/`fileSize`).

## The host key

A dedicated key: secp256k1, 33 bytes compressed in the `hosts` row
(`host_key`), signatures 64 bytes r‖s with low s. Not the account's key (a
host's account may be held by several people or by no passkey at all) and
not the node's block-signing key (a host need not produce). One key per
account in v1: a host with several nodes gives them the same key, or a later
version lists several.

## Sealing (the client's side; the host never sees it)

- Each file has its own random 32-byte content key. The file is cut into
  parts of `1 MiB − 16` bytes; each part is AES-256-GCM under that key, the
  nonce is the part's number, the additional data is
  `x-files.part.v1`; each sealed part is one block.
- The content key is sealed to the account's own **encryption key in the app**
  (`psibase_app_keys::seal_to`, context `x-files.FileKey.v1`). Only the vault
  of the account can open it (`app_decap`).
- The tree is one record (`xfiles_wire::Tree`, pssz: each file's path, size,
  parts, sealed key, and the content id of the file's **plain** bytes under
  `unixfs-v1-2025`), sealed whole to the account's encryption key in the app
  (`seal_to`, context `x-files.Tree.v1`) and stored as **one block**; that
  block's content id is the account's root. One block is at most 1 MiB, so
  v1 holds some thousands of files per host (a 36-byte id for each MiB of
  each file, plus about 200 bytes a file): past that the client says so. A
  tree of several blocks is not built.
- A file that anybody but its owner reads (any of the three levels) is
  stored unsealed: the host can read it. It is served to others only once
  its owner says who (`POST /permission`).

Two copies of a file are known to be the same by the content id of the plain
bytes, which the client computes and checks after every copy; a host cannot
compute it for a sealed file and is not asked to.

## Who may call a host (CORS and the page's policy)

`x-files` answers `Access-Control-Allow-Origin: *`, methods `GET, POST,
OPTIONS`, headers `Authorization, Content-Type, Range`, and lets a page read
`X-Files-State`, `X-Files-Size`, `Retry-After`, `Content-Range`,
`Accept-Ranges`, `Content-Length`, `ETag`. A page of ANY domain can therefore
read a public file, and use a session it was given. That is safe **for the
host**: nothing is answered on the strength of anything a browser adds by
itself (no cookie; the token is held only by the account's client), so a
page that can read an answer learns nothing it could not ask for directly.

What keeps **a page** from contacting a host is not the host. It is the
next section.

## Reaching a host: one path, enforced in one place (DESIGN; not all built)

**The rule.** A request to a host, of any app, in a browser, is made by the
supervisor's page `/outside.html` and by nothing else, for a host that is on
the person's list for that app. That page exists (`host::outside`,
`packages/user/Supervisor/OUTSIDE-HOSTS.md`): it is the one page of the
network whose policy lets it connect outside (`connect-src https:`), about
forty lines run in it and nothing of an app, it takes one request at a time
from the supervisor's own frame, and **it reads the person's list itself**
before each request and refuses what is not on it (by page's app, plugin's
app and exact host). A terminal (`clpsi`) keeps the same list and asks at the
terminal. An app's plugin reaches a host by `host::outside("x-files.<domain>",
…)`, the way the Rust store here already does (`client/src/store.rs`,
`Outside`).

So:

- **No app's page and no app's site policy names a host.** Files' policy
  stays `connect-src 'self' profiles.{{root}}`; Home's stays as it is. There
  is no `*.{{root}}` and no `x-files.{{root}}` in any policy. A script
  injected into an app's page has no address of any host it can connect to,
  under the root or outside it: the browser refuses. What it can still do is
  call its own app's plugin, which is bounded as said in "What an app's page
  may ask of its plugin".
- **A host under the network's root is reached the same way as one outside
  it**, and needs the same line on the person's list. An account's site that
  merely sits under the root gets nothing by sitting there.
- **The person's list is the allowlist, and only the person's press writes
  it.** The dock (Home) draws the question, as built: only after a press,
  only for the app in front, only for a domain the Hosts registry has
  (naming who registered it), once, and a refusal is kept. On "Allow" the
  dock writes `(app, app, x-files.<domain>)` to the supervisor's list;
  Settings lists the lines and removes them.
- A page's bytes go page → its app's plugin → supervisor → `/outside.html`.
  One answer is at most 1 MiB, which is one block.

**What is built, and what this replaces.** Built: `/outside.html`, its
policy, the list and its check (the platform's); the Rust store on it; the
dock's question with the registry check, the press and the kept refusal.
Built before this design and TO BE REMOVED when the two missing pieces
below exist, with nothing kept beside the one path: the dock's own request
to a host (`dock.hosts.fetch`, Home `askHost`'s `fetch`), Home's own list of
approvals (`hosts` in the account's settings, which the supervisor's list
replaces), and the TS library's two transports (`directTransport`, the
page's own request to a host under the root; and the one through Home). The
Files page then stores through its plugin's Rust store, as Chat does. Neither
of those two transports works in a browser as packaged today (no policy
allows them), so nothing that works is lost.

**What is missing, and is not this package's to build (the supervisor's):**

1. **A way for the dock's "Allow" to write the supervisor's list.** Today
   the list is written only from the supervisor's own frame by hand
   (`outsideHosts.set`, for a developer or a test) or by `clpsi`; "the
   browser's question and the list's screen" are open in
   `OUTSIDE-HOSTS.md`. Needed: a call on the DOCK's own channel to the
   supervisor (the channels named `dock/<app>`, which no page's channel can
   be) to add and remove a line and to read the list; or the supervisor
   draws the question itself. Either way no app's page and no plugin can
   write it, as now.
2. **A development network.** `/outside.html` connects to `https:` only.
   Settled: no `http` exception; a development network is served over https
   with a development CA ("Trying it"). The x-files walks run that way; the
   supervisor's path itself is still proven only against a played host.

### The dock's call to the supervisor's outside list (PROPOSED to the supervisor; not built)

What the dock needs of the supervisor, said once so that both sides build to
it. It is on the dock's own channels only: messages of the dock's top page
(`home.<network>`) to the supervisor's frame with `channel: "dock/<app>"`,
the same envelope as the dock's `call` today (`{ type:
"CLIENT_PLUGIN_REQUEST", channel, action, id, … }`, answered `{ type:
"CLIENT_PLUGIN_MESSAGE", channel, action: "reply", id, … }`). No page's
channel can have that name, no plugin has a host call for any of this.

A LINE is the triple the platform's list already keeps, all strings:

| member | what | form |
|---|---|---|
| `app` | the page's app: the app the person is in | an account name, as `outside-store.ts` checks it (lower case, at most 18) |
| `via` | the plugin's app that makes the request; for an app's own plugin the same as `app` | the same |
| `host` | the exact host the request goes to | `x-files.<domain>`: lower case, `<domain>` as the Hosts registry keeps one (two labels or more of letters, digits, `-`); NO port, no path, no scheme. For a host of files the dock never writes another form. (The platform's list also takes `:port`; the dock does not use it.) |

Three actions. `channel` is `dock/<app>` and names the SAME app as the
line's `app` (the supervisor refuses a line for another app than its
channel's):

| action | the dock sends | answered | 
|---|---|---|
| `outside-list` | `{ id }` | `{ id, ok: true, lines: [{ app, via, host, at }] }`: this channel's app's lines for who is signed in, `at` the time it was added (ms) |
| `outside-add` | `{ id, app, via, host, asked: { app, via, host, shown_ms } }` | `{ id, ok: true }`; said again for a line that is there: the same, nothing changes |
| `outside-remove` | `{ id, app, via, host }` | `{ id, ok: true }`; for a line that is not there: the same |

`asked` in an add is the question the person answered, as the dock drew it:
the same triple, and how long the question had been on the screen when
"Allow" was pressed (`shown_ms`). The supervisor refuses an add whose
`asked` is not the same triple as the line.

Refusals are `{ id, ok: false, why: "<word>" }`, nothing changed:

| `why` | when |
|---|---|
| `not-the-dock` | the message is not from the top page of the network's dock, or the channel is not a `dock/…` one |
| `not-signed-in` | nobody is signed in at the supervisor, or not who the dock says |
| `not-this-app` | the line's `app` is not the channel's app, or the supervisor has no page of that app open under this dock (the app is not one the person can be looking at) |
| `not-a-line` | `app`, `via` or `host` is not of the form above, or `asked` differs from the line |
| `too-soon` | `shown_ms` is under 1200: the question was not up long enough to have been read |
| `full` | more than 16 hosts for one `(app, via)` |

**The press, and what proves it.** The dock sends `outside-add` only from
the handler of a trusted click on "Allow" in its own bar, in the same turn.
That question came up only because (1) the dock's own top page read
`navigator.userActivation.isActive` as true when the app asked (a press in
the app's frame sets it for the pages above; a script cannot), (2) the app
was the one in front, (3) the Hosts registry had the domain, (4) the person
had not refused it before; and its buttons take no press for 1200 ms after
it appears. WHAT THE SUPERVISOR CAN CHECK OF THIS ITSELF: where the message
came from (`event.origin` the dock's, `event.source` its top window), the
channel, the form of the line, that it has a page of that app, `asked`, and
`shown_ms`. WHAT IT CANNOT: the press. A press in the dock's page does not
give the supervisor's frame an activation of its own (a browser passes one
up to the pages above a frame and to same-origin frames below, not down to
a frame of another origin), so the press is the dock's word. If the
supervisor is to hold the press itself and not take the dock's word, the
"Allow" button has to be drawn in a frame of the supervisor's own origin
(as the vault's approval is): the same three actions then stand, with `add`
sent by that frame.

*Run in a browser (headless Chromium, "Chrome for Testing" build 1255,
against a development chain over https, 2026-12-13):* a request an app's
script posts with no press: the dock's top page reads `isActive` false,
answers `no-press`, draws nothing. The same request posted by the handler
of a real click on a button INSIDE the app's frame (another origin than
the dock's): the dock's top page reads `isActive` true, reads the registry
and draws the question naming who registered the domain. The same request
8 s after a press: `isActive` false again. (A debugger's script injection
counts as a press to the browser, so the walk measures on timers and reads
afterwards.) Safari and Firefox are NOT VERIFIED. The same run found that
the dock asked the registry only where the store lists the Hosts app, so
on a network that had installed and not listed it every question was
answered "not registered": the dock now reads the Hosts registry listed or
not. The dock FAILS CLOSED: only the browser's own
`navigator.userActivation.isActive === true` at the dock's top page is a
press; where a browser has no `userActivation`, or does not report a press
made inside a framed app to the page above it, no question is drawn and no
line is added (`pressedNow`, with its test
"fails closed where the browser does not say the person pressed"). The
consequence is accepted and stated: on such a browser a person cannot add a
host until its behaviour is verified and, if need be, the press is taken
another way.

**What the dock does with the answers.** `ok` to an add: it tells the app
`host-allowed`. Any refusal: it tells the app `allowed: false` and says the
`why` in its own words; nothing is kept. Settings lists `outside-list` of
each app and removes with `outside-remove`. A "Don't allow" is the dock's
own to keep (`hostsRefused` in the account's settings): the supervisor's
list has only what is allowed.

**What the browser enforces, and what code enforces.** The browser: no page
but `/outside.html` connects to a host. Code, in one place: `/outside.html`
checks the list. Code, before a line is on the list: the dock's question
(registry, press). What a host is sent once it is on the list is the app's
plugin's doing: only to a domain it verified (the two-way binding above).
Not enforced by anything: that a registered domain is controlled by the
account that registered it (the registry takes any account's claim); the
plugin's challenge is what shows that the node at the domain holds that
account's key.

## The Files page through its plugin: how bytes cross (PROPOSED; not built)

Today Files' page drives a host from TypeScript and asks its plugin only to
sign. The direction is the other: the page asks its plugin for FILES, and
the plugin's Rust store (the one Chat uses) talks to the host through the
platform's way out. The one real question is how a large file crosses
between page and plugin, since an exchange with a plugin is capped at
1 MiB each way and neither side may hold a whole file in memory.

**A file crosses in parts of at most 1 MiB, one call a part, the page
pulling or pushing.** A part is what a host's block already is, so nothing
is cut twice.

| Call (the Files app's own page only) | Takes | Answers |
|---|---|---|
| `put_begin(place, path, size, first_part_sha256, sealed)` | where and what | `{ upload, part_size, have }`: an id, the size of a part, and how many parts the place holds already (a resumed upload: the plugin kept its list of parts in its own table, keyed by place, path, size and that hash) |
| `put_part(upload, index, bytes)` | one part, at most `part_size` | `{ stored }`: sealed where the file is sealed, stored, its id kept in the plugin's list. Any order; the same index again is the same part |
| `put_end(upload)` | | `{ cid, sequence }`: the file's top block written, the list of files moved to name it, the plugin's list of parts forgotten |
| `put_abort(upload)` | | the parts stored for it are dropped by the account's signed order |
| `stat(place, path)` | | `{ cid, size, parts, sealed, read }` |
| `get_part(place, cid, index)` | | one part's bytes, checked against its id and opened where sealed. No state: any order, again after a failure |
| `copy(from, to, path)` / `move(...)` | two places | `{ job }`. Between two hosts the plugin carries the parts itself: no byte passes through the page |
| `job(job)` | | `{ parts_done, parts, state }`; the plugin also says `changed` on its event channel when it moves |
| `cancel(job)` | | stops it; what it had stored at the destination is dropped |

- PROGRESS is the page's own count of parts answered (and `job` for what the
  plugin carries alone). CANCEL for an upload or a download is the page
  not asking for the next part, and `put_abort`.
- AT MOST FOUR parts are in flight for one file (the page's choice up to
  what the plugin allows; a fifth call waits). That bounds memory on both
  sides at about 4 MiB a file.
- The page reads a file to send with `File.slice` and writes one it
  receives to a file handle or, where there is none, a list of blobs; a
  part's buffer is handed over, not copied, on the page's side of the
  supervisor.
- The plugin asks the person what it asks today (making a file public), in
  `put_end` or in the permission call, never per part.
- GONE WITH THIS: the eleven signing methods a page reaches now
  (`hosts_handler!`), the TypeScript host store, its transports and Home's
  fetch for an app. The device store and the content-id code stay in
  TypeScript: they touch no host.

Not known until it is built and measured: what a part costs crossing page,
supervisor and plugin twice (each crossing may copy 1 MiB), and so what
speed an upload reaches against the 40 to 50 MiB/s the TypeScript store
measures on one machine. If that is poor the cure is the supervisor
handing the plugin a part by reference, not a larger part.

## The sweep of blocks no root names (DESIGN ONLY; not built; to be built after the Inbox review)

THE GAP IT CLOSES. A device stores blocks, moves the root, and then
signs the order to drop what the move superseded. What waits to be
dropped is in that device's memory only. A device that goes away between
the root move and the drop (a closed tab, a crash, a lost phone) leaves
blocks at the host that no root names: the old open segment's copies,
the tails a merge replaced, the manifest before. They cost the account
room for ever and nothing removes them.

WHO MAY SWEEP: THE ACCOUNT, IN THE APP, AND NOBODY ELSE. A sweep is the
client's work ending in the account's ordinary signed drop. THE HOST
NEVER SWEEPS AND CANNOT: what a root names is sealed, and "the host
never works out what is unnamed now" stays true. Any device of the
account may do it; it needs nothing of the device that left.

HOW BLOCKS NAMED BY NO ROOT ARE FOUND (by the library, the same in Rust
and TypeScript):

1. Read the root and the manifest; note the root's sequence.
2. NAMED = the root's own block, every block the manifest names (for
   logs: `logs::named`, every device's closed segments, tails and open
   segment; for files: every file's top block and its parts, through
   every folder), and whatever the app's one extra entry names (a
   snapshot).
3. KEPT = the account's blocks in the app as the host lists them
   (`GET /v1/blocks`, by pages).
4. CANDIDATES = KEPT less NAMED, less three things:
   - BLOCKS STORED A SHORT WHILE AGO. A writer stores a block FIRST and
     moves the root to name it AFTER; between the two the block is
     unnamed and must not be taken from under it. The drop's own rule
     (taken only while the root is still the one looked at) does not
     cover this: the root has not moved yet. So a candidate must have
     been stored MORE THAN 24 HOURS ago. This needs one thing new at
     the host: the pin's row keeps WHEN IT WAS STORED (`stored_ms`, set
     when the account's pin is made, not changed by storing the same
     block again), and the list answers it. A writer that stored a block
     and has not named it within 24 hours has given up; its next try
     stores it again;
   - BLOCKS AN OUTBOX PERMISSION HOLDS ("Inbox and outbox", 2): an
     outbox item is held by its permission and named by no root on
     purpose. The list says so for each block (`held`), and the sweep
     leaves them; they go by their own rules;
   - BLOCKS WITH A READ LEVEL OTHER THAN "the owner alone" (the list
     answers `read`): somebody was let read them, so they are not
     leftovers of a root move. The app decides about those, not a sweep.
5. Sign ONE drop for the candidates (at most `LIST_PAGE` an order) at
   the sequence of step 1. The host takes it only while that is still
   the root and only if it is later than the last drop taken; 409:
   start again from step 1.

WHEN: at open and when idle, never on the send path; at most once a day
for an app at a host (the library keeps when it last swept in the
device's own tables); and at once where `room()` says the account is
near full. One request a page of 1,000 blocks, one signature when there
is something to drop, none when there is not.

WHAT IT COSTS AND WHO IS CREDITED. The list is the account's own read.
At a host nothing is paid out for deleting: keeping is charged by the
month, and from the moment the drop is taken THE ACCOUNT WHOSE SIGNED
ORDER DELETED THEM (the deleter, who is here also the one who was
paying) stops being charged for those bytes. The host takes nothing for
it. (The standing rule's credit to the deleter with a share to everyone
is the chain's, where storage is bought; it has no counterpart at a
host, and this text does not invent one.)

WHAT IT MUST NOT DO, and the tests that say so when it is built: drop a
block stored under 24 hours ago (a writer between store and root move
keeps its block); drop a block an outbox permission holds; drop anything
after the root moved (409, nothing dropped); drop a block another
device's log names (two devices, one sweeping while the other appends);
and it must drop the leftovers of a merge cut after its root move, which
is the case it exists for (`client/tests/tails.rs` already makes that
cut).

NOT COVERED: blocks of a root the account no longer has a manifest for
(an app it stopped using). Nothing names them and nothing sweeps them
unless the app is opened; the Files page could offer "remove everything
of <app> at <host>" as the person's own act. Not designed here.

## Inbox and outbox (DESIGN ONLY; nothing of it is built; for review before any code)

THE OWNER'S DESIGN, in his words: "chain mail would work best if the
receiver's host gave each user an inbox, any other user may post a single
IPFS id + account name to that provider... then when checking your mail,
you see user X sent me an IPFS address, who is their provider.. let me go
fetch my mail from their provider. The cost to the host is at most Users^2
enteries if every user sent every other user a message. If multiple
messages need to be sent it is juts an update. as the messages get nested
in an IPFS folder with a single root. After the recipient has fetched the
files they clear the entry on their host. With that in play, the receiver
can first attempt to fetch that IPFS via WebRTC directly to you then going
to your provider if you are not online. Publishing to the blockchain
should be last-resort".

His rulings since, each in his words:

- WHO PAYS THE FETCH: "if the ipfs file has meta data of "guest users",
  each guest may download the file one time while billing the user who
  pinned it.. or the host can use the free grace to cover the user from
  the other hosting provider. The file can be set to auto-delete after
  fetch... so in effect each host has an inbox and an out box... and IPFS
  links can pass through them".
- A DOWNLOAD CUT HALFWAY: "I think it stays open until the sender clears
  their outbox".
- WHERE: "These inbox/outbox should be stored in a node-local mail db top
  root".
- A PERSON WITH NO HOST: "on chain is an option they report the host as
  the chain if they don't want any other host".
- ONE ENTRY FOR AN ACCOUNT, NOT FOR AN APP: "no, one entry per account,
  not per account/app... whoever is coordinating the account organizes
  all apps under one IPFS root. so this should be a feature coordinated
  by Home as part of message passing. Home fetches the IPFS root, then
  takes the folder for the app in question and returns just the sub
  folder."

So there are three things: AN ENTRY in the receiver's inbox (one small row
that says "this account has something for you, here"), ONE FOLDER in the
sender's outbox for that receiver (a sub-folder for each app, under one
root, with the receiver named as a guest), and A FETCH by the receiver.
THE CHAIN IS ONE OF THE HOSTS A PERSON MAY NAME (7): it carries an
account's inbox and outbox where that account CHOSE it, and nothing of
anybody's otherwise. Nothing ever falls to the chain by itself.

**It is the account's, and Home runs it.** "Whoever is coordinating the
account" is HOME in the dock; in a terminal, clpsi plays that part. Called
THE COORDINATOR below. It, and nothing else: builds the root, posts the
offer, lists the inbox, fetches a root (directly, then from the host),
clears, acks, and hands each app ONLY its own sub-folder. AN APP'S PLUGIN
NEVER POSTS AN OFFER AND NEVER SEES THE ROOT OR ANOTHER APP'S SUB-FOLDER:
it asks the coordinator, through the dock's message passing (the calls
are in 3A). Any app passes sealed files from one account to another this
way: Chat's messages for somebody offline, a file shared with three
people, an invitation to a room, Mail's letters. What differs is only
what the app seals inside its sub-folder.

**One inbox host for an account, and its outbox is there too.** An
account takes its inbox at ONE host: the first of its list in the
registry unless it names another of the list (`setInbox`). That is the
only host that takes offers for it; any other host, listed by the account
or not, answers a post for it exactly as for an account it has never
heard of, so a post is no test of "does X use host H". The same host
holds what the account offers (its outbox), and is the `at` of its
offers. A coordinator looks at that one inbox, not at every host of the
list.

### 1. The entry, and the host's doors (feature `inbox`)

**One entry for each (receiver, sender): two accounts, and no app in
it.** One replaceable entry and one root, however many apps the two use.
The bound is the owner's: at most accounts × accounts entries, and the
caps in 5 hold it lower. No rule about apps is needed at the host,
because the host never hears of one.

THE ENTRY IS THE SENDER'S SIGNED WORD, kept whole by the host and handed
whole to the receiver, so that the receiver checks it and need not believe
the host. A host cannot make an entry or change one. It CAN withhold one,
or hand back an older one it was told to replace; what catches that is
end to end, not here: the sender is shown "not yet received" until the
receiver's ack comes back (8).

    Offer { from, to,                 // the two accounts, 8 bytes each
            at: String,               // the domain of the SENDER's inbox host, at most 64 bytes
            root: [u8; 36],           // the content id of the folder's top block AS IT IS NOW; all zero only when the folder is empty
            bytes: u64,               // everything that waits under `root`, in bytes; the receiver fetches no more than this
            sequence: u64,            // this sender's count for this receiver: 1, 2, 3...
            acked: u64,               // "I have everything of YOURS up to this sequence" (8); 0: nothing said
            time_ms: u64, expires_ms: u64 }
    SignedOffer { offer, signature[64] }      // at most 256 bytes, whatever the folder holds

**Who signs, and as what: ONE owner of these statements, and the verifier
checks it is that one.** An offer, a clear and an inbox rule are THE
COORDINATOR'S, never an app's. The coordinator is A ROLE (Home today,
clpsi in a terminal, another dock tomorrow), not an app, and it acts
under A RESERVED LABEL THAT CANNOT BE AN ACCOUNT'S NAME:
`psibase/coordinator`. (Labels beginning `psibase/` are the platform's;
an account name has no `/`.) Written `the coordinator's label` below.

**HOW AN OFFER, A CLEAR AND AN INBOX RULE ARE AUTHENTICATED IS PENDING
THE OWNER.** Two ways are before him: (a) KEY AGREEMENT AND MACs, with
no signatures at all; (b) THE ACCOUNT'S STATEMENT KEY. THIS TEXT DOES
NOT SETTLE IT. Wherever it says "signed", "signature", `SignedOffer` or
"signed order" of these three, read "authenticated by whichever is
chosen". What is fixed whichever is chosen: NOTHING DERIVED FROM THE
ENCRYPTION ROOT EVER SIGNS (the first-contact key and its children seal
and open and do nothing else; the reviewer's caution, taken); the
authentication is the coordinator's and bound to the reserved label,
never an app's; and a verifier takes neither the label nor the account
from the message. What differs, to be worked out when it is chosen:
under (a) only the two accounts can check an offer, so a HOST CANNOT:
it would bound a sender by its session alone, could not tell a forged
entry from a true one (the receiver discards it), and the "reply
proved by the receiver's own offer" in 5 and the chain service's check
in 7 need another form; under (b) everything below stands as written.

WHY NOT AN APP'S NAME SUCH AS `home` (the reviewer's correction of the
first proposal, taken):

1. Under `home`, the authority would be whatever the broker will stamp
   as the app `home`: any plugin in Home's package now or later, or
   whatever code replaces it on Home's account. Home HAS a client plugin
   today (`packages/user/Home/client-plugin`), and by the broker's rule
   as the key design states it its calls are stamped `home`: so "no plugin call is ever
   stamped `home`" is NOT TRUE TODAY and could not be made true. Under a
   reserved label the BROKER CAN NEVER PRODUCE THE STAMP: it stamps the
   account name of the module that asked, and this is not one. No plugin
   call of any app, Home's included, reaches it.
2. The coordinator is a role, and several things play it.
3. The only thing that can obtain a signature or a key under the label
   is then the vault's own coordinator operation, below.

WHAT USES THE LABEL:

- the coordinator's SESSION at a host (the inbox and outbox doors take a
  session under the label and no other);
- its ORDERS (`offer`, `clear`, `inbox-rule`, and the permissions of
  outbox items), signed by the account's key under the label; the host,
  the receiver's coordinator and the chain's service each verify against
  THAT key and no app's, taking the label from nothing in the message.
  One signing path: when x-files' orders move to the account's statement
  key these move with the rest, as statements whose app field is the
  label and whose type is the order's name;
- the account's SPACE at its inbox host for what the coordinator keeps
  (its manifest, the outbox, what it fetched): counted and charged to
  the account in one place;
- THE TOP BLOCK'S SEAL: to the receiver's key under the label (2).

**The paths that can produce a signature or a key under the label,
listed, and where each is closed.** As far as a host can tell, whoever
holds the account's key under the label IS the coordinator. So:

| Path | Today | What is asked |
|---|---|---|
| A plugin's call through the broker (`app_pub`, `app_decap`, the signing call): the app is the broker's stamp, never an argument | the stamp is the asking module's account name, so it cannot be the label. NOT VERIFIED BY ME: whether the vault itself would refuse an app string that is not an account name if one reached it | THE VAULT REFUSES, in every operation that takes an app (`app_sig_key`, `app_secret`, the statement signing, the decapsulations), ANY APP THAT IS NOT A VALID ACCOUNT NAME. So even a broker gone wrong cannot ask for the label |
| THE VAULT'S COORDINATOR OPERATIONS (new): open a session, sign an offer / a clear / an inbox rule / an outbox permission, seal and open a top block | do not exist | ONE SET, WITH THE LABEL FIXED INSIDE THE VAULT AND NEVER AN ARGUMENT, reachable ONLY on the dock's top page's own channel to the vault, never through the broker. Each signs a record of a type the vault knows (it builds the record's frame; it is not handed a digest) |
| The terminal: clpsi's vault process | is handed roots at login and derives for the app its broker stamps | the same operation set in clpsi's vault process, for the terminal itself and for no app run in it; and the hand-off must carry what derives the label's keys (it is "a third, named item" in the key design's words, not something the decryption master quietly gives) |
| x-files, at a host | READ IN THE CODE: a session's app must parse as an account name (`account_of`; else 400 "not an account and an app"), and then ANY such name is taken: `app_sig_key` derives the key for whatever number is named; nothing checks that the app exists or who asks | x-files takes a session whose app is not an account name ONLY for this one label, verifies it against the label's published key, and lets the inbox and outbox doors be used by that session alone |
| The published key a verifier checks against | an account publishes roots from which a host derives an APP's key by the app's number; nothing is published for a label | the account's row gains the coordinator's two public keys (one that signs, one that is sealed to), or a rule to derive them that no account number can collide with: the key design's to choose |

WHOSE EACH ASK IS: the vault's two (refusing non-account apps; the
coordinator operations) and the published keys: the key roots' builder
and the reviewer. The terminal's: clpsi's owner. x-files' session rule:
this work.

WHAT A COMPROMISED DOCK PAGE COULD DO WITH IT: everything the coordinator
can (post, clear and refuse in the person's name; read which apps wrote;
drop what waits). That is already true of the dock, which holds the
person's session with every app; the label adds no new holder of power,
it names the one there is. What it could NOT do: open an app's
sub-folder or file (below).

**The coordinator cannot read an app's mail: checked against every step
of this text.** An app's sub-folder block and files are sealed by the
app's own plugin, under keys the vault gives only to that app's stamp.
The steps where the coordinator handles them, and what it is given in
each: `put` and `offer` (3A): sealed bytes and content ids, no key;
storing one message for several receivers: the same sealed file once,
its key boxed for each receiver INSIDE the app's sub-folder block or
inside the file, never beside it; the fetch: sealed blocks by content
id; holding a sub-folder for an app the person does not have, and the
notice "<sender> sent you something in <app>": the app's NAME and the
sizes from the top block, nothing from inside; `read` and `done`: sealed
bytes back to the app. No step hands the coordinator a content key or a
plaintext. WHAT IT DOES LEARN, and it is not nothing: which apps a
sender wrote in, how many files, their sizes, and when.

| Door at the RECEIVER's inbox host | Who | What |
|---|---|---|
| `POST /v1/inbox/<to>` | a session of the SENDER under the coordinator's label | `SignedOffer` → 200. Taken where: this host is `to`'s inbox host; the signature is the sender's key in `home` and `from` is the session's account; `at` is the domain of `from`'s own inbox host (the host reads the registry's rows on chain, hidden or not); `time_ms` is within five minutes of the host's clock and `expires_ms` at most ninety days after it; and `sequence` is GREATER than that of the entry it holds from this sender, which it then REPLACES. Not greater: 409, AND THE ANSWER CARRIES THE `SignedOffer` THE HOST HOLDS, so a sender that lost its count reads its own last offer back and goes on from there. |
| `GET /v1/inbox[?after=<from>]` | a session of the RECEIVER under the coordinator's label | → `Offers { offers: [SignedOffer], more }`, 200 at a time, in the order of the senders' names. Its own inbox and nobody else's. Counted as the receiver's own read (bytes out, a request), like any read of its own. |
| `POST /v1/inbox/clear` | the RECEIVER's signed order (`Clear { to, host, domain, entries: [(from, sequence)], time_ms }`, at most 200 entries, one signature) | → `Cleared { entries }`. AN ENTRY GOES ONLY IF ITS SEQUENCE IS THE ONE NAMED: an offer that arrived meanwhile has a greater one and stays. Taken once and never after a later one, as a drop is (the host keeps the `time_ms` of the last clear taken for the account). |
| `POST /v1/inbox/rule` | the RECEIVER's signed order (`InboxRule { to, host, domain, refuse: [account], only: [account], only_these: bool, time_ms }`, each list at most 256) | Replaces the account's rule here (5). Taken only if later than the last; where the host holds NO rule for the account (it lost it), one of any time. `GET /v1/inbox/rule`: its own, to a session of the receiver. |

So "several messages are just an update": anything new in any app is a new
top block and the next sequence, replacing the entry. AN ACK NEVER EMPTIES
AN ENTRY: `root` and `bytes` always say the folder as it is, so an offer
that only raises `acked` carries the same root as the one before and
loses nothing the receiver has not fetched yet. No ack is sent for an
offer that only raised `acked`, and an ack alone is never put on chain.

A session is what a sender needs to post (it is what lets the host bound
a sender before it checks a signature); the signature is what makes the
entry the sender's. Clearing and the rule are signed orders and not a
session's word for the reason a drop is: what holds a session must not be
able to make a person's mail vanish, or let a refused sender back in.

AFTER A CLEAR THE HOST KEEPS NOTHING of the pair (no "last sequence": that
would be the Users² rows for good). So a sender's old offer could be
posted again inside its five minutes by whatever holds the sender's
session, and the receiver's host could hand a cleared one back. THE
RECEIVER'S COORDINATOR GUARDS ITSELF: it refuses any offer past its
`expires_ms`, and it keeps, for each sender, the highest sequence it has
handled and the latest `expires_ms` among the offers it handled, and
clears unfetched any offer not above that sequence. WHERE: in the
coordinator's own store at the receiver's host (the account's space
under the coordinator's label), so every device of the account has it and a new device does not
fetch everything again. WHEN A ROW GOES: when that latest expiry has
passed; any offer it guarded against is refused as expired from then on.

THE SENDER'S SIDE OF A LOST ENTRY (a host that lost its `mail` state, see
"Where it is stored"): when it opens, the sender's coordinator POSTS
AGAIN EVERY OFFER NOT YET ACKED, WITH THE SAME SEQUENCE and a new
`time_ms`. 409: the host still holds it (or a later one), nothing to do.
200: it had been lost and is back. The receiver's guard above takes the
same sequence twice as one.

An entry past `expires_ms` is removed by the host: a few of the oldest
with each post anywhere, and, where a post finds an inbox full, THAT
inbox's expired entries first, before it answers.

### 2. The outbox: one folder for a receiver, a sub-folder for each app

AN OUTBOX ITEM is a file the sender keeps at its own inbox host, in the
account's space under the coordinator's label, with GUESTS named on it. For each receiver
the sender's coordinator keeps ONE FOLDER:

- THE TOP BLOCK, sealed to the receiver's ACCOUNT-LEVEL key (below): a
  list with one line for each app that has something waiting: the app,
  the content id of the app's sub-folder block (more than one only after
  two devices offered at once, below), and the content ids and sizes of
  the files under each. Its content id is the offer's `root`; the
  sizes and its own add up to the offer's `bytes`;
- FOR EACH APP, A SUB-FOLDER BLOCK, sealed BY THE APP'S PLUGIN to the
  receiver's key FOR THAT APP: whatever the app needs to say about its
  files, and it is the app's alone to shape (for Mail: the messages
  waiting, oldest first, each with its key boxed to the receiver; for an
  app whose files already carry what each reader needs, NOTHING BUT THE
  ORDER, or nothing at all). The coordinator stores it and cannot read
  it;
- THE FILES, each sealed by the app under a key of its own.
- Beside them the host keeps, for each receiver, the sender's last
  sequence and current top block (the outbox's row), so the count is not
  only on a device.

**Two writers: the main hazard of one root for every app, and its rule.**
A person's two devices (two Homes), each for a different app or the same
one, can both change the folder for one receiver at once. If each simply
posted "sequence N+1" with its own root, the host would keep one and the
other's mail would be gone with nobody told. So THE FOLDER IS NEVER
BUILT FROM ONE DEVICE'S MEMORY:

- THE FOLDER'S STATE (for each receiver: the pair's sequence, and for
  each app its line) IS KEPT IN THE COORDINATOR'S OWN MANIFEST at the
  sender's host (the account's space under the label), sealed to the account
  itself. (The top block cannot serve: it is sealed to the receiver and
  the sender cannot open it.) That manifest's root moves as every root of
  x-files moves: by merge and retry. A device that finds the root moved
  reads it, merges, and asks again; the host lets one through at a time.
- THE MERGE OF A LINE. An app's line is A SET OF SUB-FOLDER BLOCKS, not
  one. An app's `offer` adds one block and names the blocks it takes the
  place of (those it had seen: 3A). Merging two states: the union of the
  blocks, less every block that either side's offer replaced. So two
  devices of one app offering at once leave BOTH blocks in the line; the
  receiver's app is handed both, and the sender's app, which is told
  what its line holds, folds them into one at its next offer. Two
  different apps offering at once touch different lines and merge with
  no rule at all. Nothing is ever dropped by a merge that an offer did
  not name.
- THE SEQUENCE IS PART OF THAT STATE: a root move that changes a
  receiver's folder raises that pair's sequence by one, and a merge takes
  the greater of the two and adds one. Since the host takes one root
  move at a time, no two different folders ever carry one sequence.
- THE TOP BLOCK AND THE OFFER ARE WRITTEN FROM THE STATE AFTER ITS ROOT
  MOVED, never before. A device whose post is answered 409 (a later
  offer is held) has nothing to do: the later one was built from a state
  that already had its change in it.

AN UPDATE IN ONE APP RE-ROOTS THE WHOLE FOLDER: the app hands the
coordinator its new sub-folder block; the coordinator writes a new top
block with that one line changed, and offers it with the next sequence.
The sequence is for the pair of accounts; the ack (8) is for a root.
Nothing of the other apps is stored or fetched again: their lines name
the same content ids as before.

ONE MESSAGE TO SEVERAL RECEIVERS IS STORED ONCE. Folders are per
receiver, files are not: a file is named by its content id, and the same
id stands in the sub-folder of each receiver it is for. ITS PERMISSION
NAMES ALL OF THOSE RECEIVERS AS ITS GUESTS (at most 64); a top block and
a sub-folder block have exactly one guest, their receiver. The file's key
is boxed once for each receiver, in that receiver's sub-folder block.
Adding a receiver later is a new permission for the file with the longer
list; the rows of the guests already named stay.

A GROUP, AND WHAT IT COSTS. A message to a group of n members is ONE file
in the sender's outbox with the n members as its guests, and each
member's folder names that same content id. NO SECOND SEALING OF THE
MESSAGE'S KEY IS ASKED FOR: where the file itself already holds a slot
for each member (Chat's envelope does), the app's sub-folder block lists
content ids and nothing more. What it costs beyond the one file: for
each member a new top block (a few hundred bytes) and one offer, so n
small blocks stored, n permissions' worth in one signature (one permit
names up to 1,000 content ids), n offer signatures, and n posts to as
many different hosts as the members have (up to n; the first post to a
host in a while is a session first, two requests more). For 32 members
at 31 hosts: one file, 32 top blocks, 32 offers, about 32 to 94
requests. This is why a live app does not offer while its direct
channel works (3).

**Sealing, and what each party can then tell.**

- AN APP'S SUB-FOLDER AND FILES: to the receiver's key FOR THAT APP, as
  `keyOf(receiver, app)` gives it (APP-KEYS-DESIGN.md 6C.3): the app's
  child of the receiver's first-contact key until the receiver has a row
  for the app; the per-app key rows stay. THE KEY ASK RIDES IN THE
  MESSAGE, as 6C.2 binds it. Another app's plugin, and the coordinator,
  open nothing of it.
- THE TOP BLOCK: to the receiver's key UNDER THE COORDINATOR'S LABEL (the
  one the account publishes for it, 1), which only the vault's
  coordinator operation opens. So THE HOSTS LEARN THE PAIR OF
  ACCOUNTS AND THE SIZES, NOT WHICH APPS; THE RECEIVER'S HOME LEARNS
  WHICH APPS A SENDER WROTE IN, and nothing inside them.
- A receiver with no `Account` row cannot be sealed to: nothing is
  offered (`no-keys`), as in every app.

**Guests are the permission's list of readers, with four things added.
Not a second mechanism.** What is built already: the owner's signed
permission (`Permit { cids, read, readers }`) with the level `LIST` and at
most 64 readers, and its replay rule. It gains four fields (x-files has
not been released: the one wire version takes them, and the vectors
change with it; there is no second form):

    once: bool            // GUESTS: the owner pays for each reader's download of each of these, up to the bound below
    delete_fetched: bool  // delete each of these when every guest has been answered for all of it
    expires_ms: u64       // 0: never. Past it the permission is over (below)
    replaces: Vec<cid>    // items this permission's take the place of: their permissions end in the same step

and the host keeps one row for each (content id, guest): `Taken { owner,
cid, guest, billed_bytes, billed_requests, answered }` where `answered`
is one bit for each part of the file (at most about 200 bytes a row for
the largest file; they count as the owner's). "The outbox" is the
permissions with `once` set: `GET /v1/outbox` lists the owner's own with
each guest's row, and the last sequence for each receiver.

AN OUTBOX ITEM IS HELD BY ITS PERMISSION, NOT BY A ROOT OF THE ACCOUNT'S:
no manifest need name it, and the host keeps it while the permission
stands. (The sweep of blocks no root names, which is DESIGNED BELOW AND
NOT BUILT, must spare what an outbox permission holds.) That is what lets
the host delete it without leaving a root naming something gone. THE
PERMISSION OF AN OUTBOX ITEM IS KEPT WITH THE ITEM, under the `mail`
root, not on the block's row ("Where it is stored").

*Read level and sealed stay two separate things.* Read level: `LIST`: the
host hands the bytes to the guests, signed in at it under the coordinator's label, and to
nobody else. Sealed: the receiver alone can read what they say; the
sender's host and its operators hold the bytes and cannot read them. NOT
CHOSEN: "anyone who knows the content id may read" (the public level): the
receiver's host sees the content id in the entry.

**"One time", made exact.**

- ACCESS: AN OUTBOX ITEM STAYS FETCHABLE BY ITS NAMED GUESTS UNTIL THE
  SENDER CLEARS IT (takes the guest off, or drops the item), or its
  delete-after-fetch or its expiry removes it. Nothing else closes it: no
  confirmation is asked of a guest and no window runs out. A download cut
  halfway is resumed whenever the guest comes back. This is the owner's
  word.
- WHO PAYS (the coordinator's reading of the ruling, and the default):
  "one time" bounds THE PINNER'S BILL, not the guest's access. The
  service never learns whether a part arrived (it is the node that sends
  the bytes), so nothing here turns on "sent whole" or on "after the
  bytes went". THE COUNT IS RAISED BEFORE THE SEND, IN ONE WRITING
  SECTION OF `mail`, AND THAT SECTION'S ANSWER SAYS WHO PAYS THIS READ:
  it adds the read's bytes to `billed_bytes` and one to `billed_requests`
  if both then stay at or under K × THE ITEM'S SIZE and K × ITS NUMBER OF
  PARTS, and answers "the pinner"; otherwise it changes nothing and
  answers "the guest". The root has one writer, so requests made at the
  same moment come one after another and each sees what the others
  added: sixteen sessions asking for one part at once are sixteen reads
  counted, not sixteen that each found the count at zero. K is a setting
  of the host, `guest_times`, default 2: one whole download, and one more
  for what was cut and asked again. A read answered "the guest" is the
  guest's own to pay (4), or refused where the guest has nothing at that
  host. The guest may still read; the pinner's bill has stopped.
- WHAT THE PINNER IS EXPOSED TO, exactly: for each item, K × size ×
  guests in bytes and K × parts × guests in requests, whatever a guest
  does (many small ranges, every read dropped at the last byte, the same
  part many times at once). For one 1 MB message to 64 guests with
  K = 2: 128 MB of reads and 128 requests at most. AND ONE THING A GUEST
  CANNOT CAUSE: a host that loses power forgets the counts back to what
  last reached its disk ("Where it is stored"), and those guests may
  draw again. So the honest figure is K × SIZE × GUESTS × (1 + THE
  HOST'S POWER LOSSES while the item is out).
- "FETCHED", for deleting: THE HOST HAS ANSWERED THAT GUEST A REQUEST
  COVERING EVERY PART OF THE ITEM (every bit of `answered`; a bit is set,
  in the same section as the count, when the read covers the whole part).
  It is the host's knowledge of what it was asked and answered. IT DOES
  NOT SAY THE BYTES ARRIVED, still less that the guest kept them.
- AN UPDATE COSTS ONLY WHAT IS NEW, with nothing more built: the new root
  is a new top block (small, with a row of its own); the sub-folder
  blocks and files it lists that the guest already took keep their rows
  and what was billed on them. The receiver fetches the top block and
  then only the content ids it does not have. THE OLD TOP BLOCK AND A
  REPLACED SUB-FOLDER BLOCK DO NOT PILE UP: the permission for the new
  ones names them in `replaces`, and the host ends their permissions and
  deletes them in the same step. A new permission for a content id that
  has rows keeps them for the guests still named and removes those of
  guests no longer named.
- WHERE IT IS COUNTED: in the pinner's own bytes out and requests for the
  month (the account, the coordinator's space), as its own reads are, and again in a
  figure of its own on the signed statement (`guest_out`), so a pinner
  sees what its guests cost it.

**Expiry: one rule.** Past `expires_ms` the permission is over: guests are
refused, and THE ITEM IS DELETED, whether or not `delete_fetched` is set,
UNLESS A ROOT OF THE SENDER NAMES IT (then it is the sender's ordinary
file from there on, read by the sender alone). Nothing is held, unreadable
and charged, for ever.

**Deleting after the fetch.** With `delete_fetched` the host deletes an
item when every guest named for it has been answered for all of it (as
"fetched" is defined above); the rows go with it. Said plainly, since it
deletes on the host's knowledge and not the receiver's: A TRANSFER THAT
WAS ANSWERED AND THEN CUT IS GONE WITH IT. So:

- IT IS NOT SET BY DEFAULT (Mail does not set it); an item is cleared on
  the ack (8). It is for what can be offered again or is not worth
  keeping, and is an app's choice for its own files only: never set on a
  top block;
- a message to several guests goes when the LAST of them was answered;
- TAKING A GUEST OFF THE LIST CAN MAKE "ALL ANSWERED" TRUE AT ONCE: the
  item is then deleted in that step. An app that takes a guest off says
  so first where others have already fetched.

WHO THE DELETER IS: the pinner. The host deletes on the pinner's own
signed word given in advance (the permission); it is the pinner's kept
bytes that fall from that moment, and the host takes nothing for doing
it. (At a host there is no credit to pay out: keeping is charged by the
month and deleting ends the charge.) A guest who comes after: 410, "its
owner had it deleted".

What a send costs the sender: the blocks; two signatures by the
coordinator, neither of which asks the person anything (the permission at
its own host, the offer); two requests to the receiver's host with a
session open, four without.

### 3. The fetch

**Direct first; the hosts only when that failed.** THE RULE FOR EVERY APP
THAT HAS A LIVE CHANNEL TO THE RECEIVER (Chat): it sends over that
channel first, and where the receiver's app acks there, NOTHING IS PUT IN
THE OUTBOX AND NOTHING IS OFFERED: no host learns that the two wrote.
The outbox and the inbox are THE FALLBACK, taken when no ack has come in
about 10 seconds (the app's figure). An app with no live channel (Mail)
may always offer. And where something WAS offered and the receiver then
got it over a verified direct channel, the coordinators' ack goes over
that channel too (the same signed `acked` figure, in a message and not
an offer): no post is needed for it.

**Nothing pushes an inbox to anybody: it is a look.** A request to a host
is made only inside a call a page started, so nothing at the host can
wake an app, and there is no event as the chain had. HOME LOOKS: when it
opens and, while its page is open, on its own timer: EVERY 30 SECONDS by
default (a setting of the person's, 15 seconds to 10 minutes; one small
request, the receiver's own). A sender who is online and may reach the
receiver through the dock's peer channel says "look now", and Home looks
at once. An app is told by `changed` (3A) and never looks itself. At a look Home lists the inbox at the account's
inbox host (the chain's rows, where the account named the chain, 7), and
for each offer checks: the signature against the
sender's key under the coordinator's label from the chain; `to`; that it is not past
`expires_ms`; that its sequence is above what it has handled (1); and
the refuse list (5). Then, for each sender:

1. DIRECT, where the sender is one the dock lets it reach and is online
   (the dock's peer channel; the bytes over the connection set up on it):
   it asks for the blocks by content id and checks each against its id,
   so nothing about the channel needs believing. About three seconds are
   given to this. Nobody pays a host for it. BY DEFAULT ONLY BETWEEN
   CONTACTS: a direct connection shows each side the other's network
   address.
2. THE SENDER'S HOST, named by the offer's `at`. Before anything is sent
   there the domain is verified as every host is (the registry has it for
   an account, and the node at it answers that account's challenge), and
   it is reached by the one path (the supervisor's outside page, the
   person's list).

WHAT IS FETCHED, AND WHERE IT IS PUT: the top block, which the
coordinator opens; then every sub-folder block and file it lists that
the account does not have yet, AS THEY ARE (sealed; the coordinator opens
none of them), into the coordinator's own store at the receiver's host.
THEN the entry is cleared and the ack raised (8). So an entry is cleared
for all of the account's devices only once what it named is where all of
them read it, and nothing waits on an app being open.

HOW MUCH: never more than the offer's `bytes`, which the sender signed; a
top block whose sizes add up to more is refused, and a file longer than
the top block says is cut off and refused. FROM AN ACCOUNT THAT IS NOT A
CONTACT the coordinator fetches by itself only up to a figure (default
10 MB, a setting of the person's) and asks above it ("<sender> has sent
240 MB. Fetch it?"). The money is the sender's own to lose; this is about
a stranger spending the receiver's time, line and storage.

HANDING AN APP ITS SUB-FOLDER: the coordinator keeps, for each (sender,
app), the content id of the sub-folder block it last handed that app.
Where the top block's line for the app names another, it tells the app
"your sub-folder from <sender> changed" (3A), and the app reads its
sub-folder block and its files, and nothing else, from the coordinator.

AN APP THAT IS NOT INSTALLED, OR NOT APPROVED, ON THE RECEIVER'S SIDE:
the coordinator holds the sub-folder unread and Home shows "<sender> sent
you something in <app>", with the app's name as the sender's coordinator
wrote it and not a link it supplied. It is handed over when the person
opens the app and approves it, or dropped when the person says so. Held
bytes count to the receiver's own allowance; what is held for apps the
person does not have is capped (default 10 MB for a sender, the same
setting) and refused above.

A GUEST REFUSED BY THE SENDER'S HOST for having nothing there (past what
the pinner pays, 4): the entry stays, and Home says so in words ("mail
from <sender> is waiting at <host>, which will not send it again without
payment"), rather than nothing.

HOW THE RECEIVER FINDS THE SENDER'S HOST: THE OFFER SAYS IT (`at`, under
the sender's signature, and checked by the receiver's host against the
registry when the offer was taken). It is the sender's inbox host, so a
reply is posted there with no look-up.

HOW THE SENDER FINDS THE RECEIVER'S HOST: THE REGISTRY SAYS IT, TO ANY
SIGNED-IN ACCOUNT, BY DEFAULT (`inboxOf`). The host an account takes its
inbox at is readable by signed-in accounts, as the rows of its keys are:
without that nobody could write to anybody. Nothing else of the list is
told (the other hosts, the deposit and what was drawn stay with the
account and the host named). THE PERSON MAY HIDE IT, and the setting says
in plain words what that does: "People you are not in contact with will
not be able to write to you while you are offline." Hidden, a sender
still learns it where the two are in contact already (every offer names
its sender's host) or the receiver is online and the dock asks it;
otherwise the sender is told `no-inbox` and NOTHING GOES TO THE CHAIN:
the chain takes mail only for an account that named it (7). (CHANGED BY
THE OWNER'S RULING ON THE CHAIN AS A HOST: the earlier wording, in which
a hidden host sent strangers to the chain, is withdrawn here; the words
in the Hosts note and page follow when this is built.)

ONE PATH, NO EXCEPTION, AND WHAT THAT COSTS: a host is reached only if the
person's list has it. Mail from somebody at a host the person has never
allowed therefore waits behind one question, asked once for a host.
ONE QUESTION FOR A STRANGER, ASKED BY HOME: where the sender is also
somebody the person has not accepted, the question about the host and
the app's own "a stranger wants to write to you" are THE SAME QUESTION,
not two: "<sender>, who is not in your contacts, has sent you something
in <app>, kept at <host>. Fetch it?" with "Fetch", "Not now" and "Refuse
<sender>" (which puts the sender on the refuse list, 5). The app is
handed the sub-folder marked as from an account the person just
accepted, and asks nothing again. THE
QUESTION STAYS (the review's advice, taken): a hostile `at` host learns
the receiver's network address and account and the moment of each fetch,
and the question is the only gate. WHAT "ALLOW" GIVES, said in the
question: from then on mail from EVERY sender at that host is fetched
without asking.

CHANGING THE INBOX HOST MUST NOT STRAND ENTRIES. The receiver's side:
before the inbox host is changed the coordinator drains the old inbox
(fetch, store, clear); and THE OLD HOST GOES ON ANSWERING THE RECEIVER'S
`GET /v1/inbox` AND CLEAR FOR 30 DAYS after it stops being the inbox
host, taking no new post in that time (it answers senders as for an
unknown account, and they look the host up again), then drops what is
left. The sender's side: every waiting item and its permission is at the
new host before the first offer naming the new `at` is posted; the
offers still out name the old host, which keeps serving their guests
until the sender clears there.

### 3A. What an app calls (the dock's message passing; PROPOSED shape)

In the style of the dock's calls for hosts outside the network: a page's
library asks the dock, the dock answers by the page's own number for the
request, and what the dock does it does as the account, never as the
app. WHICH APP ASKS IS THE DOCK'S KNOWLEDGE (the frame the message came
from), NEVER AN ARGUMENT. In common-lib, `dock.pass`; a plugin reaches
the same calls through its host. Under clpsi the terminal answers them.

    // SENDING
    put(to: string[], bytes) -> cid
        // "Keep this sealed file in my sub-folder for these accounts." At most 1 MiB a call (a larger file is
        // its parts, as everywhere); `to` at most 64. Nothing is offered yet.
    mine(to: string) -> [{ folder: cid, files: cid[] }]
        // What the app's line for `to` holds now. More than one only after two devices offered at once.
    offer(to: string, folder: bytes, files: cid[], replaces: cid[], options?: { expiresDays?, deleteFetched? }) -> { sequence }
        // "Add this sealed sub-folder block for `to`, with these files under it (each one `put` for `to` before),
        // in the place of the blocks named in `replaces`" (those `mine` showed it). The coordinator stores the
        // block, moves its own root (merging, 2), writes the top block, signs the permissions and the offer,
        // posts it (after its 2 seconds of gathering). An empty `folder`: only take `replaces` out.
        // Answers when the receiver's host took it, or with a word: `no-inbox` (the receiver named no inbox
        // host this sender can learn of: nothing is sent), `no-keys`, `held` (inbox full or the host away: it will be tried again; the app is told
        // by `sent`), `files-full`.
    sent(listener: ({ to, sequence, state }) => void)
        // `state`: "posted", "received" (the receiver's ack covers it: the app may now offer a sub-folder
        // without it), "never-fetched" (it expired).

    // RECEIVING
    waiting() -> [{ from, accepted: "contact" | "just-now", folders: [{ folder: cid, files: [{ cid, size }] }] }]
        // The app's own sub-folders that changed since it last said `done` (several from one sender only
        // after two of the sender's devices offered at once).
    changed(listener: ({ from, folder, files }) => void)
        // "Your sub-folder from `from` changed."
    read(from: string, cid, range?) -> bytes
        // The sub-folder block or one of ITS files, sealed as the sender's app sealed it. Any other content
        // id: refused, whoever's it is.
    done(from: string, folder: cid)
        // "I have what I need of that sub-folder in my own store." The coordinator may drop its copy.

What an app CANNOT do through these: name another app; learn that another
app has anything waiting; see the top block, the offer, the sender's
host or a sequence of the pair; reach a host. What the coordinator
cannot do: open a sub-folder or a file.

FUEL AND APPROVAL (issue #2531 of the psibase repository, by number): a
call here is an app's call like any other and falls under the app's
approval and budget in Home. Posting an offer is no transaction and
costs no fuel. WHAT IS METERED, FOR THE APP THAT ASKED, and shown with
its budget: the bytes it has waiting in the outbox (kept bytes, charged
by the host to the account); the requests to hosts made for it; and its
guests' reads (Home knows which app each file is of from its own top
blocks, and the host's statement gives the reads for each file's
guests). An app over the limit the person set gets `over-budget` from
`put` and `offer`, and nothing is sent. WHERE THE CHAIN IS A PARTY'S
HOST (7) a post or a stored block IS a transaction: Home's own, under
the fuel rules as any transaction, with the budget the person gave the
app it is for.

### 4. Who pays what

| What | Who pays | Bound |
|---|---|---|
| The outbox at the sender's host | the sender (the account that pinned it), from its deposit there, as for anything it stores | its allowance; for an app, its budget in Home (3A) |
| The entry at the receiver's host (256 bytes) and the post | NOBODY IS CHARGED. It is not counted to the receiver's allowance, and a sender needs no deposit at a host it only posts to | the caps in 5: that is the whole bound, and why they are hard |
| The receiver's look at its inbox, and its own copy of what it fetched | the receiver, as any read and any stored bytes of its own | 200 entries a request; the caps in 3 |
| A guest's FETCH at the sender's host | THE PINNER (2). The guest is known by its session at that host (`/v1/as`, the coordinator's label) and needs no deposit there | K × size × guests, K × parts × guests requests (and 2 on a host's power loss) |
| A guest's reads past that, or when the pinner is over its own allowance | the guest, out of what that host lets any account run up without a deposit (the host's `credit_limit`, its "free grace"); refused over it | the host's figure, WHICH IS FOR LIFE: what an account owes a host never starts again by itself, so an account with no deposit has that much of repeats at a host, once |

THE HOST'S CHOICE (a setting of the node, `guest_reads`): `pinner` (THE
DEFAULT: as the table says) or `grace`: the host does not bill the pinner
for guests at all and lets each guest's reads fall on the free grace. A
host that sets `grace` carries other hosts' customers' reads itself, up
to its figure for each account, once for each account that ever comes;
and accounts are bounded only by invitations. That is its business
decision, and the default does not make it for it.

This is the standing rule ("the signed-in user pays") with one stated
exception that the payer signs for: the pinner names the guests and so
agrees to K downloads each at most.

### 5. Abuse and its bounds

ONE ENTRY A SENDING ACCOUNT is the owner's bound. With it, each a setting
of the node with the default given. EVERY COUNT IS FOR THE SENDER'S
ACCOUNT, AND A POST THAT IS REFUSED COUNTS:

- a sender must be an account with key roots and a session under the coordinator's label at
  the host (sessions are 16 an account);
- a sender's posts to ONE receiver: A BUCKET, not an hourly count, since
  every app of the pair shares it and a live app's every message,
  receipt and reaction is an update: 30 AT ONCE, REFILLING ONE EVERY 10
  SECONDS (360 an hour sustained). An update replaces; this bounds
  churn, not mail. AND HOME BATCHES: on the host path it gathers the
  apps' updates for a receiver for 2 SECONDS before it writes one top
  block and one offer (so a burst of ten messages is one post). The
  direct path is not delayed by this;
- the DIFFERENT receivers one sender posts to at a host: 50 a day (what a
  mass sender runs into). NOT COUNTED: A REPLY OR AN ACK, PROVED AS
  SUCH: a post that carries beside it an unexpired `SignedOffer` FROM
  that receiver TO the sender (the one being answered). The host checks
  that signature as it checks any (the receiver is its own customer),
  so "they wrote to me first" is shown, not claimed;
- an inbox holds at most 1,000 entries (256 KB) FROM SENDERS NOT ON ITS
  `only` LIST; entries from accounts on that list are counted apart (at
  most 256), so strangers cannot crowd out the people an account has
  named;
- THE RECEIVER'S RULE, kept at its host by its signed order (`InboxRule`,
  1): senders it REFUSES (at most 256), and `only` (at most 256): with
  `only_these` set nobody else can post; without it the list still marks
  who is counted apart. A refused sender is answered exactly as for a
  full inbox. THE COORDINATOR KEEPS THE ACCOUNT'S COPY in its own store
  and, when it opens, asks the host for the rule it holds and posts its
  own again where the host has none or an older one: a host that lost
  its `mail` state must not silently let refused senders back;
- the host takes offers only as the inbox host of the account.

**A FULL INBOX OR A REFUSAL NEVER LEADS TO THE CHAIN.** `inbox-full` (and
a refusal, which looks the same), a host that is down, a host that does
not answer: the sender's coordinator HOLDS the offer, the app is told
`held`, the person sees "not yet delivered", and it is tried again (after
a minute, then doubling to once a day). It does not publish. Otherwise
whoever fills an inbox, or a host by going silent, would make every
honest sender pay a fee and record who they write to; and a refused
sender would get round the refuse list by one row. THE CHAIN IS USED
ONLY WHERE AN ACCOUNT NAMED IT AS ITS HOST (7), never as where things
fall.

NOT DETERMINED, and the bound rests on it: WHAT AN INVITATION COSTS.
Nothing above bounds a person who makes many accounts and posts from
each; the invitations are the only bound, and this text does not know
their price or their limit.

Free, and bounded only by the counts above: a sender's posts (each a
small write under the `mail` root's own writer, not the chain's or the
other services').

### 6. What each party learns, and what it does not

- THE RECEIVER'S HOST: that this account has something for this account,
  when, how often it changes, and how many bytes wait (`bytes` is in the
  offer); the sender's host; the folder's content id (which says nothing
  by itself); when the receiver looks and clears; whom the receiver
  refuses or names (the rule); both parties' network addresses. NOT in
  which apps, and NOT the content.
- THE SENDER'S HOST: that the sender keeps these blocks and named this
  receiver a guest (so: who writes to whom), their sizes and number and
  when they change; when the receiver fetches, how much, and from which
  network address. NOT in which apps (every block is in the one space
  of the coordinator), and NOT the content.
- THE RECEIVER'S HOME: which apps a sender wrote in, and the sizes. NOT
  the content (it has no app's key).
- AN APP: its own sub-folders, and nothing of any other app's.
- THE SENDER, WITH NO ACK FROM THE RECEIVER: `GET /v1/outbox` shows it
  what its host answered each guest, and so roughly when a receiver
  fetched. A receiver cannot fetch from the host without the sender
  being able to see that it did.
- So BOTH HOSTS LEARN WHO WRITES TO WHOM, WHEN AND HOW MUCH. Nobody but
  the two accounts learns in which apps, or what.
- A HOST THE RECEIVER ALLOWED ONCE (3): from then on it learns the
  receiver's network address and the moment of every fetch from any
  sender there.
- A DIRECT FETCH: neither host learns of the fetch; the introducer learns
  that the two connected; each side learns the other's network address.
- THE CHAIN: nothing of a pair neither of whom named it. Where one did:
  what 7 says, for every node, for good.
- NOT DONE: hiding the sender from the receiver's host. One entry a
  sender, the session bound and the refuse list all need the host to know
  who posts.

### 7. The chain as a host (the owner: "they report the host as the chain if they don't want any other host")

AN ACCOUNT THAT WANTS NO OTHER HOST NAMES THE CHAIN. It is the person's
explicit choice, made in Home, recorded in the Hosts registry as the
account's inbox host (`setInbox` takes, beside a host of the list, the
one reserved value that means "this network itself"; `inboxOf` answers
it like any other, and an offer's `at` is then the reserved word `chain`
and not a domain). Before it is set Home says what it costs, in these
words or plainer: "Everything sent to you and by you while you are
offline will be kept on the network itself. Every node keeps, for good
and readable by whoever runs one, that you and each person wrote to each
other, when, and how much. Nobody but the two of you can read what was
written. Sending costs you network fees."

THEN ITS INBOX AND ITS OUTBOX ARE ROWS OF ONE SMALL SERVICE (called
`mailbox` here), with the same doors in the form of actions:

THE INBOX ON CHAIN: one row for each (receiver, sender), the offer and
nothing else (about 110 bytes without its authentication, 256 at most
with it), replaced by a greater sequence. The same caps as a host's
inbox, kept by the service: one row a sender; `expires` at most ninety
days; at most 1,000 rows for a receiver from senders not on its `only`
list; a sender's rows for different receivers at most 50 at a time.
READS ARE DEFAULT DENY: the query service answers a row to `to` and
`from` and nobody else. The receiver's `clear(from, sequence)` deletes
it where the sequence is the one named; anybody's `sweep(n)` deletes
rows past their expiry; every `offer` sweeps a few of that receiver's
first. THE RECEIVER'S REFUSE AND `only` LISTS ARE NOT PUT ON CHAIN
(every node would read whom a person refuses): its coordinator applies
them when it reads its rows, and never fetches a refused sender's.

THE OUTBOX ON CHAIN HOLDS THE SEALED BODY: each block of the sender's
folder for a receiver (the top block, the apps' sub-folder blocks, the
files) is a row: its content id, the owner, its guests (the receivers),
its expiry, and its bytes. THE SENDER PAYS for the transaction and the
storage. THE SIZE BOUND AND THE PADDING ARE THOSE OF THE CHAIN MAILBOXES
OF TODAY: a block is at most 16 KiB (Chat's mailbox bound; a larger
thing is not sent this way, and Home says "too large to send without a
host"), an account's outbox at most 256 KiB in all, and every block is
filled up to its step of the "Hide message length" ladder before it is
sealed (a multiple of 256 bytes up to 4 KiB, then sixteenths of the
power of two), the sender's setting, default on. Guests READ by query,
default deny (the owner and the guests); a read is the reader's own
query at its own node and nobody is billed for it, so "one time" has
nothing to bound here. REMOVED BY THE SENDER'S CLEAR (on the ack, 8),
and by anybody's sweep after expiry; WHOEVER'S TRANSACTION DELETES A ROW
IS CREDITED as the standing rule says: the deleter, with the share to
everyone.

THE FOUR CASES, and what the chain learns in each:

| Sender | Receiver | The entry | The body | The chain learns |
|---|---|---|---|---|
| at a host | at a host | the receiver's host | the sender's host | NOTHING |
| ON CHAIN | at a host | the receiver's host, `at` = `chain` | rows on chain; the receiver's coordinator reads them by query at its own node (no outside host, no question to ask) | that the sender has these blocks for these guests: THE PAIR, THE SIZES (to the padding's step), THE TIMES |
| at a host | ON CHAIN | a row on chain (the sender pays that transaction) | the sender's host; the receiver fetches there as any guest does (the question "fetch from this host?" applies) | THE PAIR, THE TIMES, the total `bytes` and the sender's host's name; not the blocks |
| ON CHAIN | ON CHAIN | a row on chain | rows on chain | all of the above |

WHAT "LEARNS" MEANS ON A CHAIN, said plainly because it is the whole
price: default deny keeps the rows from apps and other accounts, NOT
from whoever runs a node; and the actions that wrote them stay in the
chain's history on every node after the rows are deleted. The pair, the
sizes and the times are PUBLIC AND PERMANENT. The content is sealed and
stays so only as long as the keys do: a body on chain can be kept by
anybody for the day a key leaks, which a body at a host that deleted it
cannot.

A PERSON WHO WRITES TO SOMEBODY ON CHAIN did not choose the chain: Home
says so before the first such send ("<receiver> keeps their mail on the
network itself: that you wrote to them, and when, will be recorded
there for good") and the person may decline.

DIRECT DELIVERY STAYS FIRST in every case (3): two people online with a
live channel put nothing on chain and nothing at a host.

WHAT NEVER HAPPENS: a full inbox, a refusal, a silent or absent host
sending anything to the chain (5). An account with no host that did NOT
name the chain has no inbox and no outbox: it can be written to and can
write only directly, while both are online, and Home says so and offers
the two ways out (a host; or the network itself, with the words above).

### 8. When the sender clears its outbox

An item stays until the sender clears it (2). "The receiver cleared its
entry" is said to the receiver's host, not to the sender. WHAT TELLS THE
SENDER IT MAY CLEAR IS THE ACK RIDING AN OFFER BACK: `acked` in the
receiver's offer to the sender ("I have everything of yours up to
sequence N"). THE ACK IS FOR A ROOT: the receiver's coordinator raises it
when everything that root named is in its own store (3), however it
fetched, in its next offer to that sender: with something of its own, or
with its folder as it stands (`root` unchanged; zero only if it has
nothing waiting for the sender). On an ack the sender's coordinator
tells each app whose sub-folder was in that root `received` (3A). An app
then offers a sub-folder without what was received; the coordinator
writes the new top block, which `replaces` the old, and drops, by its own
signed drop, every file that no sub-folder of any receiver lists any
more (it knows the lists: they are in its own top blocks).

UNTIL THE ACK the person is shown "sent, not yet received": that, and not
the host's 200, is what tells a person their mail arrived, and it is what
shows up a host that withheld an entry.

Without an ack: `GET /v1/outbox` shows the sender what each guest was
answered, which may be shown ("fetched from the host") but is not cleared
on; `delete_fetched`, where an app set it for a file, removes it once all
were answered; and `expires_ms`, the same figure the offer carries, ends
it whatever was said (2). AN OFFER THAT EXPIRES UNFETCHED: the apps are
told `never-fetched`, and the person may send again.

### 9. What would move onto this (A LIST; nothing is moved)

Mail (`packages/user/Mail` on `claude/mail`), all of it on chain today:
the pointer rows of `send` (`{ reader, id }` to `{ from, host, content
id, size, sent, expires }`: the entry, now the account's); THE BODY ROWS
(its own note calls them a platform gap: "no host-side store that serves
bytes to an authenticated account only"): Mail's sub-folder in the
outbox; `take` (`done`, and the coordinator's clear and ack); `recall`
(an offer of the sub-folder without the message); `sweep` (expiry at the
two hosts); `knock`, `answer`, `unknock`, `sweepKnocks` (a knock is for
an account that cannot be sealed to; with a first-contact key at every
account's creation it becomes a stranger's first offer and the question
in 3).

Chat (`packages/user/Chat`): the mailbox of `send` (the body row and one
inbox row a recipient), `ack`, `sweep`. Not `signal` (a live event, kept
nowhere), and not the rooms.

Both would call `dock.pass` (3A) and stop keeping a mailbox of their own.


NO SECOND PATH: when this is built and an app moves onto it, that app's
own mailbox is REMOVED WHOLE in the same change, and what there is of
mail on chain is the ONE chain-as-host form of 7, the coordinator's, for
every app: Chat's `send`, `ack`, `sweep` and its head, body and inbox
rows; Mail's `send`, `take`, `recall`, `sweep`, its pointer and body
rows, and the knock family. An app has no chain mailbox of its own and
nothing reads both.

### Where it is stored (the owner: "These inbox/outbox should be stored in a node-local mail db top root")

THIS SUBSECTION IS ALSO THE ASK TO WHOEVER BUILDS THE NODE, and is written
to be read alone. Nothing of it is built. What it says of the node was READ
(not run) in `rust/node/psinode-storage/src/layout.rs`,
`rust/node/psinode-storage/src/psitri_storage.rs`,
`rust/node/psinode-native/src/db.rs`, `rust/psibase/src/db.rs` and
`doc/consensus/host-api.md`; where I could not tell, it says so.

**What the node has today.**

- THE STORE'S TOP ROOTS (`layout::TopRoot`; a number of the engine): 0 the
  fork database (the head and every block's state), 1 `NodeLocal`, 2 the
  compiled modules, 3 the head's state in one lookup. 4 to 7 are not
  assigned. `FIRST_DYNAMIC_ROOT = 8`, with this note in the code: "a
  node-local service that wants a top root of its own is not to name a
  number. Roots from FIRST_DYNAMIC_ROOT up are to be handed out by the
  node and remembered (a persistent table, service to root) ... Not
  built."
- TOP ROOT 1 IS ONE TREE OF ALL THE PERSISTENT NODE-LOCAL DATABASES: a key
  is the database's byte (`40` `subjective`, `41` `nativeSubjective`, `60`
  to `63` the node's own records), then, for `subjective`, the service,
  then the service's key. It has ONE writer: a service's section
  (`subjective_tx!`: check out, commit) takes "the write lock of the
  node-local databases" for as long as it works, for every service
  together.
- WHAT A SERVICE CAN REACH (the host API, section 2): `kvOpen(database,
  prefix, mode)` gives a handle on one of the numbered databases (`DbId`),
  and `kvGet`, `kvScan`, `kvPut`, `kvRemove`, `kvRemoveRange` work on a
  handle. A service names a DATABASE; it has no way to name a top root.
- DURABILITY is one setting for the whole store (`DatabaseConfig::sync`:
  `None`, the default, survives a crash of the process but not a power
  loss and never waits for the disk; `Flush`; `Full`).
- x-files today: every row it has (sessions, roots, pins, block rows,
  usage, periods, grace, the last permit and drop taken) is in
  `subjective`, that is in top root 1 beside every other node-local
  service's rows and the node's records. The bytes of blocks are files in
  a directory, not in the store.

**"Top root" can be read two ways here; which is taken.** (a) A TOP ROOT OF
THE ENGINE: a tree with a number and a writer of its own. (b) A DATABASE
(`DbId`), which for node-local data is today a key prefix inside top root
1. THE OWNER'S SENTENCE IS TAKEN AS (a), and not as a prefix or a new
`DbId` inside root 1, for the engine's rule: each top root has its own
writer, so mail written under its own root never waits for, and never
holds up, the chain's writer (root 0) or the one writer of root 1 that
every other node-local service shares. A prefix inside root 1 would give
none of that.

**The ask: ONE GENERAL WAY for a node-local service to own a named top
root. Not a thing for mail.** The same shape was wanted twice before (git
objects "in a node-local psitri root behind a service", and the
producer's store of pending transactions "on its own root": issues #2323
and #2276 of the psibase repository, cited by number, not read here). So:

1. DECLARED BY THE PACKAGE. A node-local service's package names the
   roots it owns (a short name each, such as `mail`; at most a few). The
   node hands out a number from `FIRST_DYNAMIC_ROOT` up when the package
   is installed on it and remembers (service, name) to number in a
   persistent table of its own, as the note in `layout.rs` says. No
   service ever sees or names a number.
2. OPENED ONLY BY THAT SERVICE: a call beside `kvOpen` that takes the
   root's NAME, a prefix and a mode, and gives a handle the existing
   `kvGet`, `kvScan`, `kvPut`, `kvRemove`, `kvRemoveRange` take as they
   take any handle. Another service that names it is refused; nothing is
   exported to another service unless the owner does it by
   `exportHandles`.
3. READ OR WRITE SAID BEFORE THE SESSION OPENS: a section on a named root
   says at its start whether it writes. Readers take no lock and see what
   was last committed; a writing section is that root's one writer until
   its commit or abort, and holds nothing of root 1 or root 0.
4. CHANGED ONLY THROUGH THE ENGINE'S TRANSACTION: the section commits or
   aborts whole. Whether one section may write BOTH a named root and
   `subjective`, and in what order they commit, is the node builder's to
   say; x-files will be written so that no step needs the two to commit
   together (below).
5. DURABILITY PER ROOT, OPT-IN, said at the commit: default `None` as
   today, and asking for more on one root must not slow a commit of any
   other root. What mail needs is below.
6. NEVER CONSENSUS, NEVER SYNCED: not in a block, not in any state root,
   not sent to a peer, does not follow forks, is not undone by an aborted
   transaction or block (as `subjective` is not).
7. SNAPSHOTS AND BACKUPS: a snapshot of the chain's state does not hold a
   named root (I read snapshots as chain state only; to be confirmed). A
   backup of the node's whole store directory holds it like everything
   else. An operator can DROP one named root (its tree goes in one step
   and its room comes back) without touching anything else: a command of
   the node's administrator, and the service is told at its next open
   that the root is empty.
8. SIZE AND COUNTING: the service can ask the node how many bytes a named
   root holds (a figure the engine has, not a scan); the operator can set
   a most for it, and a write over it is refused with the same "storage
   full" answer as today. Rows are counted by the service itself.

**What goes where.**

| Under the root `mail` of x-files | Stays in x-files' own rows |
|---|---|
| The inbox: one row for each (receiver, sender): the `SignedOffer` | Sessions, the roots of accounts, pins, block rows, usage and periods, grace |
| For each receiver: its counts of entries, its rule (`refuse`, `only`), the time of the last clear and of the last rule taken | The last permit and drop taken for an account in an app |
| THE OUTBOX ITEM WITH ITS PERMISSION: for each content id with `once`: the owner, the guests, `delete_fetched`, `expires_ms`. The permission of an outbox item is HERE and not on the block's row; a read by somebody who is not the owner looks here | The permission of every block that is NOT an outbox item, on its block row |
| For each (owner, receiver): the sender's last sequence and top block | The bytes of blocks (files) |
| The outbox's `Taken` rows: (content id, guest) to what was billed and the bits of what was answered | |
| The per-sender counters of the caps in 5 | |

ONE ROOT, ONE FLUSH, for what must not be half there: an outbox item and
the permission a guest's read checks are one row under `mail`, written
and flushed together. (Were the permission on the block's row in root 1,
unflushed, a power loss would leave the item listed and its guests
refused as not on any list.) The steps that touch both stores are then
only these, and neither needs the two to commit together: a block is
stored (its row, root 1) BEFORE the permission that makes it an outbox
item is taken (`mail`); an item is deleted from `mail` BEFORE its block
is unpinned. A stop between the two leaves a stored block that is no
item yet, or no longer: the owner's own block, which nobody else reads.

A guest's read: ONE writing section of `mail`, before the bytes go,
raises the row's counts and answers who pays (2).

**Durability mail needs (PROPOSED), and what each choice costs.**

| What | Level | If the host loses power |
|---|---|---|
| An inbox entry (post, clear) | the default, `None`: A POST NEVER WAITS FOR A DISK | entries back to the last write that reached the disk are gone. The sender's coordinator posts every un-acked offer again, with the same sequence, when it opens (1): 409 means it is still held |
| An outbox item with its permission (added, changed, removed) | `Flush` at that commit | nothing: it reached the disk before the sender was answered. It has to: a lost item cannot be asked for again by anybody (the receiver holds an offer of something the host would no longer serve) |
| The receiver's rule (`refuse`, `only`) | `Flush` at that commit | nothing. And should the whole root be lost or dropped, the account's coordinator posts its own copy again when it opens (5): a refused sender must not come back silently |
| The `Taken` counts | the default, `None` | THE COUNTS GO BACK to what last reached the disk, and those guests may draw again at the pinner's cost. A guest cannot cause this. So the pinner's honest bound is K × size × guests × (1 + the host's power losses while the item is out). A HOST UNWILLING TO HAVE ITS CUSTOMERS CARRY THAT SETS `Flush` FOR THE WHOLE OF `mail` (a setting of the node), and pays for it in the speed of posts |

This is why durability has to be per root and per commit.

**Why apart.** (1) Mail's writes (every post, every clear, a row for every
read a guest makes) are many and small, and would otherwise queue behind, and in
front of, every other node-local service on root 1's one writer. (2) An
operator sizes it, sees its size, compacts it and drops it by itself:
"this node's mail state is 40 MB" is one figure, and clearing it cannot
damage sessions, roots or what accounts were charged. (3) It is plainly
not consensus and not synced: nothing of who writes to whom is ever in a
tree a peer or a snapshot receives. (4) Dropped whole, it loses: the
entries (posted again by their senders, 1); the receivers' rules (posted
again by each account's coordinator when it next opens, 5; UNTIL THEN A
REFUSED SENDER IS NOT REFUSED, which is why dropping it is an
administrator's deliberate act and not a routine); the outbox's items
and permissions (the blocks stay as their owners' ordinary blocks; each
sender's coordinator signs the permissions again from its own manifest
when it opens, and until then guests are refused); and the counts
(guests may draw again). Nothing that is an account's stored data.

**And x-files' own rows.** They presumably want a named root in the same
way (`files`: block rows and pins are written on every stored block, on
root 1's one writer today), by the same general mechanism, as a later
step and not part of this. The blocks' bytes stay files.

### Decided, not determined, and still open

DECIDED BY THE OWNER: one entry for a pair of accounts, coordinated by
Home, each app handed only its sub-folder; who pays a guest's fetch; an
item stays open until the sender clears; a `mail` top root of its own.
DECIDED BY THE COORDINATOR: the inbox host is one host, readable by
signed-in accounts unless hidden (3); the question "fetch from this
host?" stays for every new host (3).

TAKEN FROM THE REVIEW (`notes/inbox-design-review.md`): the blockers
(the pinner's bill counted before the send in one section; a full inbox
never leads to the chain; an ack never empties an entry; the third,
which app an offer may name, is closed by the owner's ruling: there is
no app in an offer), every "should fix", and the addendum on storage
(a to d). FROM CHAT'S BUILDER: two writers, the bucket and batching,
acks and the caps, direct first, the look, groups, one question for a
stranger, no second path, a sender with no host. NOT TAKEN, with the
reason: "at most one open request per part" (the service cannot know
when a request has ended: the node sends the bytes; the counts raised
before the send do the same work); dropping the receiver's `clear` on
chain (kept: it is how the receiver gets the row gone, and its storage
credited, before its expiry).

ASKED OF OTHERS (1): the vault refusing any app that is not an account
name, and its coordinator operations under the reserved label; the
label's two published keys; the same operations in clpsi's vault
process. Of this work: x-files taking that one label for a session.

NOT DETERMINED: what an invitation costs (5); whether a chain snapshot
holds node-local state and whether one section may write a named root
and `subjective` together ("Where it is stored"; the node's facts there
are for its builder to confirm).

FOR THE OWNER:

1. (Ruled: the chain is a host a person may name, 7.) What that changed
   and wants his eye: a HIDDEN inbox host no longer sends strangers to
   the chain; they get `no-inbox`. And the bounds on chain: 16 KiB a
   block, 256 KiB an outbox.
2. "One time" read as a bound on what the pinner pays (K = 2), with
   access open until the sender clears: the coordinator's reading of his
   two sentences.
3. The figures: the bucket (30, one every 10 seconds), Home's 2 seconds
   of gathering, 50 receivers a day, 1,000 entries, the look every 30
   seconds, 30 days of an old inbox host answering, seven days on chain,
   10 MB from a stranger unasked.

OPEN FOR THE BUILD: three new signed orders (`offer`, `clear`,
`inbox-rule`), four fields more on the permit, the dock's `pass` calls.

## What somebody in the middle can and cannot do

Can: pass traffic along, see sizes and timing and which account talks to
which host, refuse or delay. Cannot: read a sealed file; make the client
accept a host that does not hold the key on chain; forge a root or a
counter-signature; use a session statement at another host or a second time;
substitute a block (its bytes are checked against its id by both ends).
With plain http (a development chain) a session token can be read off the
wire and used until it expires, to read sealed blocks and to delete; a root
cannot be changed with it.

## What v1 records so that receipts need no migration

For each (account, app): the whole last `RootAck` (statement with sequence,
`previous`, bytes, files, time; the account's signature; the host's time, its
measured bytes, its signature), and usage as byte-milliseconds in the month.

## A block's file and its pins

A file is not written or removed in the same step as a row. So that no pin
is ever left without its file when a store and a removal of the same bytes
meet (two accounts, one unsealed file): the last pin's going only MARKS the
block's row; then the file is removed; then the row. A store that pinned
before the mark stops the removal; one that comes while the mark is there is
answered 503 `Retry-After: 1`; every store looks for the file once more after
its pin is written and writes it again if a removal that had ended took it.
A removal the node stopped in the middle of is ended by the next store of
that block, by one request only, after 30 seconds. The rule is
`xfiles_wire::keep`; `no_pin_is_left_without_its_file` runs every order of
the steps of one removal and two stores.

## Every read writes one row, and what would end that

A read that is charged (every read: the owner's own, a reader's, a public
file's) adds to one usage row, in a transaction of the node-local database,
before the bytes are sent. The figures are exact, and they stay exact: a
host signs them and draws money on them, so they are not sampled.

The cost is not which row. On this node every write to a node-local
database goes through one writer, whichever row it is, so splitting the row
by thread or by reader would change nothing: a popular public file makes
its readers wait for one another.

What would end it is in the node, not here. PROPOSED TO THE NODE SIDE, not
built: the node already counts requests and bytes for each identity in
counters it adds to without a lock and writes down off the request path
(its usage meter); it takes the identity of a request only from `x-http`.
Either of two additions lets a local service use it: (a) a header on the
reply, read by `x-http` and not sent on, that names who is charged
(`<account>/<app>`); or (b) a row a local service may write for the socket,
as `x-http` writes the identity's. `x-files` would then name the payer on
each read, write nothing, and read the meter's rows for an account when it
closes a month, signs a statement or checks what is owed. Until then the
read path is as described above.

## What the node itself limits

`x-files` needs nothing new in the psinode binary. One limit of the binary
shapes a door: **a local service's answer can hand the node one stretch of
one stored file** (`X-Psibase-Send-File: <file>;<offset>;<length>`), and
each block is its own file. So one answer carries the bytes of one block:
a ranged read ends at its block's end, and a file of several blocks
is not sent whole in one plain `GET`. Players and this library read by
ranges, so nothing here waits for it. If the node later takes a list of
stretches, `GET /read/…` with no `Range` answers 200 with the whole file and
nothing else changes: it is the same door.

## Not built

Deposits, balances and charging (`charge`); a reader's address for a plain
`src` (`ticket`); a file sealed to each of its readers (`sealed-readers`); a
host giving bytes away to readers who are not signed in (`trial`,
`sponsored`: today a file anyone reads is always its owner's to pay);
receipts and settlement (`receipts`);
several keys per host (`host-keys`); a host keeping a copy of another's
blocks (`mirror`); several nodes of one host sharing a store; removal of an
account's data after it stops paying; garbage collection of blocks no root
reaches (the client deletes what it replaces); files of more than 1,024
blocks through the read door (they are read block by block); measuring
the time a request takes (`cpu_price`).

## Trying it

Two nodes on one machine are enough: one serves the network (its host's
domain is the network's root, so a page reaches it directly), the other is
started with another `--host` name and peers with the first (its domain is
outside the root, so a page reaches it only through Home).

1. On each node, install the service through the node's own socket (on a
   node administered with a passkey the socket is the only administrator):
   `psibase install --local -a http://<host>/ --proxy unix:<node dir>/socket --package-source <packages> -y XFiles`
2. On the chain, the host's account registers in one transaction of four
   actions of `hosts`: `register`, `setListing`, `addDomain`, `setKey`.
3. On each node, `POST /config` (through the socket) names the account, and
   `POST /unlock` gives the host's key to the node's memory (again after
   every start). `GET /whoami` then answers, and the key it names is the one
   to publish with `setKey`.
   Both nodes are served over https: `--host <name>.lvh.me --listen
   https://127.0.0.1:<port> --tls-cert <pem> --tls-key <key>` (the second
   also `--tls-trustfile <ca.pem>`, to peer with the first), with
   certificates of a development CA for `<name>.lvh.me` and
   `*.<name>.lvh.me` (`lvh.me` and every name under it is this machine).
   The CA is trusted by nothing but the test's own clients: `curl
   --cacert`, node's `NODE_EXTRA_CA_CERTS`, a headless Chromium told the
   certificates' public keys (`--ignore-certificate-errors-spki-list`); it
   is put in no keychain and no browser profile. The command-line tool goes
   through the node's socket.
4. The walk without a browser:
   `packages/local/XFiles/stores/src/walk.live.test.ts`, run with
   `XFILES_WALK=1`, `WALK_KEYS` (the built example `walk_keys` of the wire
   crate: a test vault from a seed, never part of a node or a page),
   `WALK_PSIBASE` (the `psibase` tool), `WALK_CHAIN_ID`, and where the two
   hosts are (`WALK_ROOT`, `WALK_PORT`, `WALK_OUTSIDE`, `WALK_OUTSIDE_PORT`).
   It makes an account, publishes its key roots (two transactions, the only
   ones), then: stores a 20 MiB file sealed, reads it back in a new session
   and checks it by content id, copies host to device, is refused at the
   outside host until that domain is approved, moves host to host (copy,
   read back, delete at the source), and checks that a statement made for
   one host is refused by the other, that a statement is taken once, that
   one host's token opens nothing at the other, and that a node signs no
   challenge for a domain its account did not register.

5. The Rust store and the logs against the node:
   `packages/local/XFiles/client/tests/live.rs`, run with `XFILES_LIVE=1`
   and the `LIVE_*` variables its head names (the account's key roots
   published from `LIVE_SEED` first). The supervisor is the test broker and
   the way out is `curl` to `POST /v1/as`; everything else is real.

**What an append costs at a real node** (that test, 2026-12-13, one machine,
https, a new `curl` process and TLS handshake for every request, so the
times are an upper bound for a connection that is kept):

| | requests | bytes sent | vault signatures | time |
|---|---|---|---|---|
| opening a session | 2 | | 1 | 44 ms |
| the first append of a log (300 bytes) | 4 (`GET /root`, 2 × `POST /block`, `POST /root`) | 648 | 1 | 81 ms |
| an append of 300 bytes at the start of a tail | 3 | 952 | 1 | 74 ms |
| in the middle of a tail | 3 | 8,857 | 1 | 63 ms |
| just under the cap (16 KiB) | 3 | 16,457 | 1 | 61 ms |
| the append that seals the tail (no rewrite) | 3 | 16,777 | 1 | 61 ms |
| the next (a new tail) | 3 | 702 | 1 | 66 ms |
| **average over a whole tail (53 appends)** | 3 | **8,946** | 1.11 (one a root move, one drop order every 8 appends) | 69 ms |
| the merge of 16 tails into one closed segment, once for every 256 KiB, off the send path | 20 (16 read the tails back) | 318,212 (the segment once; these tails were a little over 16 KiB each) | 2 | 502 ms |

Before tails were kept small (the open segment grew to 256 KiB) the same
test measured 247,563 bytes sent by one append near the end of a segment,
about 125 KB an append on average over a segment's life. Now it is about
9 KB, and a merge sends every record once more (256 KiB for every 256 KiB
of records). For a 300-byte chat line that is still about thirty times
the line; see
"Why not append at an offset" for what would end it.

A second device read the first one's 131 records in 57 ms; both devices
appending at once took 10 requests and 3 signatures between them (the
refused root move merged and asked again). **What can be lost:** an append
returns only when the host has counter-signed the root that names the
record, so nothing that returned is lost by this device going away; what is
lost is what the app had not yet appended, or an append still in flight
(here under 0.1 s; an earlier run on the same machine measured up to
0.4 s). An app that gathers records before appending adds its own
gathering time to that.

What these walks do not show: a real domain with a certificate, Safari or
Firefox, two machines. A registered domain carries no port, so on a development
network the outside host's port is given beside it; on a real network every
host is at `https://x-files.<domain>` and nothing else is asked.
