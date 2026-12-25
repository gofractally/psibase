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
The doors of the node's owner (`/config`, `/grace`, `/relay-usage`) have no
version: they are between an operator and their own node.

Why the path and not a header: a later version is then served **beside**
this one by the same install (`/v2/...`), with `/v1` still answered as
written here, so no client and no operator is forced to move on one day; a
proxy in front of the node can route or limit by it; and a header of our
own on every read would cost a browser one extra request (a CORS
preflight) before each.

Three rules keep v1 itself open:

1. **`/v1/whoami` lists `features`** (`xfiles_wire::feature`): `blocks`,
   `roots`, `live-set`, `permissions`, `range`, `allowance`, `statement`, `account`, `envelope`, `write-bound`, and `ice`
   where the owner configured a relay, and `test-window` at a host its
   operator set up for tests (a real client refuses such a host). A client uses a door only if its word is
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
| `GET /whoami` | → `WhoAmI { version, account, domains, key, block, block_ms, features, window_ms }`. `window_ms`: how long this host keeps a block that no root update has adopted ("The live set"). `account` is "" until the node's owner sets it. Unsigned: believed only with the two checks above. |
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
| `over-allowance` (429) | what the account used this month costs more than it paid in advance plus what this host lets an account run up; the answer says the figures (`X-Files-Owed`, `X-Files-Grace`, and `X-Files-Balance` where the node reads deposits) TO THE ACCOUNT THAT PAYS ONLY: a reader with no session of somebody's public file is told 429 and no figure | "You have used what this host allows before paying. Nothing is deleted." |
| `sign-in` (401, the read door) | the file is not one anyone may read, and no session was sent | "Sign in at this host to read this." |
| `not-listed` (404, the read door) | there is no file of that id that this signed-in reader may read (not there, or not for them: answered alike) | "This file is not shared with you." |
| `unknown-feature` (400) | the request uses something of a later version (`?t=` at the read door) | (a client that sent it falls back) |
| `too-often` (429) | relay credentials asked for more than 30 times in an hour | (nothing: the last ones are still good) |
| `no-relay` (404) | `GET /ice` at a host that runs no relay | (nothing: a host without a relay is a host) |
| `too-many-apps` (403, in the text of `POST /session`) | the account keeps or owes something at this host under 64 apps already and the session names another | "This account uses this host from too many apps." |
| `no-relay-secret` (503) | `GET /ice` at a host that names a relay, whose node's vault is open and holds no secret for it (`x-files.relay`, typed in by an administrator). Not `locked`: unlocking changes nothing | "This host has no relay set up." |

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
| `POST /block/<cid>` | the block's bytes → 201 stored, 200 stored already, each with `StoredBlock { live, free_at_ms }` (`free_at_ms`: when the host frees it unless a root update adopts it first; storing again moves it later; 0 beside `live`), 400 the bytes are not the id's, 413 over 1 MiB, 507 over the account's quota. |
| `GET /block/<cid>` | → the bytes, if this account stored it here; else 404. With `Range: bytes=a-b`, those bytes (206). 429 `over-allowance` when nothing is left (below). (The node sends the file itself.) |
| `GET /blocks[?after=<cid>]` | → `BlockList { blocks: [{ cid, size, read, readers, stored_ms, live, free_at_ms }], more, now_ms }`, 1,000 at a time, in the order of the ids. `readers`: how many accounts are on the block's list beside the owner. `stored_ms`: when the account's pin was made, by this host's clock. `live`: a root update adopted it; else `free_at_ms` is when the host frees it. A block past its time is not listed. `now_ms`: the host's clock at the answer. What an upload that was cut off reads to send only what is missing, and what the repair after a `mismatch` reads. |
| `POST /permission` | `SignedPermit { order: { account, app, host, domain, sequence, time_ms, permit: Permit { cids, read, readers } }, signature }` → `Permitted { blocks }`: who may read these files of the account's from now on (below). THE ACCOUNT'S SIGNED ORDER, taken within five minutes of its time; a session alone changes no permission. Only for blocks the account holds LIVE (one not adopted yet counts for nothing in `blocks`). 409 where `sequence` is not the root the host holds now, and 409 where `time_ms` is not later than the last order taken for the account in the app: an order is taken once, and never after a later one. |
| `GET /statement[?period=YYYYMM]` | → `SignedStatement` (below). |
| `GET /statements` | → `Periods { periods }`: the months a statement can be asked for. |
| `GET /ice` | → `Ice { urls, username, credential, expires_ms, refresh_ms }` (below); 404 `no-relay` where the host runs none. |
| `GET /root` | → the stored `RootAck`, or 404. |
| `POST /root` | `RootOrder { root, adopt, release, share, signature }` → `RootAck`: the root update with the block ids it begins and ceases to name, at most 2,048 together, and who may read those it adopts (`share: [Share { read, readers, cids }]`, at most 16; "The live set"). 409 if it is not the next; 400 where the lists or the levels are not ones (an id twice or in both lists, a level for a block not adopted); 413 `too-many`; 422 `not-stored` (with `Missing { cids }`, at most 64 named), `not-live`, `mismatch`; 507 where a block adopted by id (a copy) is over the quota, 429 `over-allowance` where the account that adopts by id has used more than it paid and may run up. A refusal applies nothing. THERE IS NO DELETING DOOR: a block goes when no account holds it live and its last store window has passed. |
| `POST /as` | ONE REQUEST IN AN ENVELOPE (feature `envelope`), for a client that can say no header: a client plugin's request to an outside host carries none (`OUTSIDE-HOSTS.md`), so the session's token cannot ride in `Authorization` and a part cannot be asked with `Range`. Body: `Enveloped { token (32 bytes or none), method, path (a door under /v1, never /as), range, json, body }`; the token is never in an address. → always 200 with `EnvelopedAnswer { status, state, size, body }`: the door's own status, its `X-Files-State` word, for a part the whole's size, and the door's own answer. Answered exactly as the request itself would be. The platform caps such an exchange at 1 MiB each way, so through an envelope a block is at most 1 MiB less the envelope (keep blocks to 1,040,000 bytes). |
| `GET /account` | → `AccountUse { account, apps: [AppUse { app, bytes, blocks, period, bytes_in, bytes_out, public_out, relay_bytes, requests, byte_ms, charge }], total: UseTotal { bytes, blocks, bytes_in, bytes_out, public_out, relay_bytes, requests, byte_ms, charge }, storage_price, net_price, quota, owed, grace, balance, unlimited, block }`: THE ACCOUNT AT THIS HOST (feature `account`). `total` is all the account's apps together (at most 64), and `owed`, `grace` and `balance` are the account's one figure: told to a session of any of its apps. `apps` is APP BY APP ONLY TO A SESSION OF THE FILES APP (`ipfs`), where a person looks at all they keep here; a session of any other app is told its own app's entry and no other, so an app the person runs does not learn which other apps of theirs keep things at this host, nor how much under each. It names no file. Not signed. |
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

| level | who reads | who pays for a read by somebody other than the owner |
|---|---|---|
| 1 `PUBLIC` | anyone, with no sign-in | a reader who is signed in: **the reader** (`bytes_out`), as at every level. A read with no session: **the owner** (`public_out`). Marking a file public is accepting the charge for the readers who are not signed in. |
| 2 `SIGNED_IN` | anyone signed in at this host, in any app | the reader (`bytes_out`) |
| 3 `LIST` | the owner, and the accounts on the file's list, signed in **in the file's app** | the reader (`bytes_out`) |

**Every block is stored at level 3 with an empty list: the owner alone.**
That is what a sealed file is and stays. The owner changes it, and changes
it back, with `POST /permission`: a signed `Permit { cids, read, readers }` (up to
2,048 ids, what one root order carries, so a whole file's blocks go in
one; `readers` only at level 3, at most 64 accounts, the whole list
each time, replacing the one before; the owner need not be on it). A
block may also be given its level AS IT IS ADOPTED, by the root order
that adopts it (`share`).

**The host knows no file. A file is shared by sharing every block it
names (RULED 2026-12-13).** A level is a block's own, and adoption by id
looks at each id's own pins; a level on a file's own id alone would leave
its parts, every sealed file (whose own id no host has) and every shared
folder unreadable and uncopiable. So:

- SHARING a file gives the level to EVERY id the file names: its parts,
  and for an unsealed file the block of its own content id
  (`xfiles_wire::live::ids_of`). A folder: every file under it. In
  permission orders of at most 2,048 ids, several for more.
- UN-SHARING is the same in reverse (level 3, no list).
- THE CLIENT'S LIST REMEMBERS IT (`TreeFile { .., read, readers }`,
  `read` 0: nobody), sealed with the list as everything in it.
- A FILE CHANGED AFTER IT WAS SHARED CARRIES THE LEVEL TO ITS NEW BLOCKS
  IN THE ROOT ORDER THAT ADOPTS THEM: `RootOrder.share` names, for a
  level, ids the order adopts; the host writes the pin live WITH that
  level in the one write. THERE IS NO WINDOW in which a block is named by
  the root and not readable by the file's readers (a permission order
  sent after the root order would leave one, and would be lost if the
  device stopped between the two). `share` is signed with the two lists
  (`delta_digest(adopt, release, share)`). A level for an id the order
  does not adopt, or for an id twice: 400, nothing applied. An adopted
  block the order says nothing of is the owner's alone, as before; so is
  a copy, unless its own order shares it.
- A block of two files (the same bytes at two paths) has the MORE OPEN
  of their levels; of two lists, the accounts of both.
- IN WHICH ORDER the client does it. Opening: the list first, then the
  blocks. Closing: the blocks first, then the list. Cut between the two,
  the list says MORE than the host gives, never less; saying it again
  finishes it.
- A FOLDER SHARED WHOLE IS REMEMBERED. The sealed list has, beside its
  files, the folders the account shared whole, each with its level
  (`Tree.folders`, `TreeFolder`). A file put into such a folder LATER
  takes the level of the nearest shared folder above it
  (`wire::folder_of`) and its blocks are adopted WITH that level in the
  root order that names them: no permission order follows, and there is
  no moment at which it is in the folder and not shared. Sharing a
  folder replaces what was remembered of the folders inside it; sharing
  it with nobody forgets it; a folder whose last file is gone is
  forgotten (a folder is its files). A file's OWN level, said after the
  folder's, stays the file's when the file changes. A file MOVED into a
  shared folder is a new path there and takes the folder's level; the
  host is told nothing of folders.
- The readers a file or a folder was shared with are in the sealed
  list; a second device reads them there. Built in the library
  (`files::Files::share`) and as the Files page's plugin call
  `share(domain, path, read, readers)`; no button in the page yet.

**An old permission played again restores nothing.** Each list replaces
the one before, so an order that put a reader ON a list, sent again after
the order that took the reader off, would put the reader back. Whatever
holds a session of the account (a page) has seen both orders go by and
could send the first again. So the order names the root it was signed at
(`sequence`: refused once the root has moved), and the
host keeps the `time_ms` of the last order it took for the account in the
app (`PermitSeen`, one row of 24 bytes) and takes only a later one. The
plugin signs each order later than the one before it, whatever the clock
says.

*What this costs.* Two devices of one account whose clocks differ: an
order signed on the slower one within that difference after the faster
one's order is refused (409) and is signed again. Clocks kept by the
network differ by well under a second, so it is rare; a counter the host
hands out would end it and is not built.

**Who pays is decided by the level AND whether the request carries a
session, in one place, `xfiles_wire::read::pays(level, session)`** (the
owner's rule: "there is one logged in user who pays for everything while
logged in"; an account that answers a request with no user pays for it
itself). A reader who has used up its own allowance is refused a public
file like any other read (429 `over-allowance`); the charge does NOT fall
to the owner instead, or a reader would move its bill by overdrawing. What
this does not and cannot stop: the same person asking again with no
session, which is the read the owner accepted when making the file public.
A page that is signed in sends its session and so pays for itself.
*Before 2026-12-13 the level alone decided and the owner paid for every
read of a public file, signed in or not; no reason for that was found in
the code or the design other than the first reading of "public: the owner
pays".*

**A page that lets a person mark a file public says, at that moment:
"Anyone can read this, and you pay for the reads by people who are not
signed in."**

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
  left → 429 `over-allowance`, for every reader with no session: that is
  the owner's exposure and the owner's to mend. (A signed-in reader's
  read is its own and goes on; a signed-in reader with nothing left of
  its own is refused the same, at any level.)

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
its own requests (through its plugin) and hands the bytes to the player. A
public file plays from its address as it is.

OPEN, THE OWNER'S, AND NOT BUILT: whether there is a `ticket` at all. Two
points to rule on.
(i) IS A LINK THAT SPENDS THE READER'S OWN ALLOWANCE ON ONE FILE
ACCEPTABLE, given the standing objection to a link that names who is
billed? As it would be: only the reader makes it (`POST /v1/ticket` with
its own session); it is a random token kept in a row at the host, as a
session's is, with {reader, the reader's app, owner, app, file, expiry};
`?t=<token>` at the read door reads that one file and bills that reader;
no secret in the address but the token itself, and nothing from the
node's vault. Whoever gets hold of the address reads that file at the
reader's cost until it ends. The alternative is what stands today: a page
feeds a player with its own requests, and a plain `src` is for public
files only.
(ii) ITS LIFE, if there is one: it ends with the session that made it and
after at most 4 hours (the operator's setting), whichever is first; the
answer carries `Referrer-Policy: no-referrer` and `Cache-Control:
private`; a token is never written into a statement or a log.
Neither point depends on the other open answer, who pays for a read by
somebody not signed in (`trial`, `sponsored`).

There is no list of an account's readable files at the host: an app
publishes ids where it wants them found.

### What is counted, for whom, and what bounds it

For each (account, app) and calendar month (UTC): `bytes_in` (what it
stored), `bytes_out` (what it read: its own files, and others' at levels 2
and 3), `public_out` (what was read of its public files with no session),
`relay_bytes`, `requests`, and storage as byte-milliseconds. The month's
`charge` is those at the host's prices on chain (`charge_of`, below).

**There is one bound, and it is money**: what the account has paid this
host in advance and the host has not drawn (`balance`: its deposit on
chain), plus what the host lets it run up before paying (`grace`), against
what it has used and the host has not drawn for (`owed`).

- `balance` is the row of the deposit's address in the token ledger
  (`{trustee: hosts, beneficiary: <account>, kind 16, tag: <host>}` in the
  network's token, the tag being the host's account number as a 64-bit
  number; `Hosts/DESIGN.md`, part A), which the node reads itself
  at the head block. It is per ACCOUNT and host, for all the account's apps.
- `grace` is **`credit_limit` in the host's own listing on chain**: one
  figure of the host's, stated where everyone reads it. The node's
  administrator may set another for single accounts (`/grace`, below): a
  figure of its own, 0, or no limit at all.
- `owed` **does not start again with a month**: it is every month's charge
  that is over, in every app (written down when the month is closed), plus
  the months still open at the host's prices now, less all the host has
  drawn on chain (`hosts` `ClaimedTable`).
- IT IS ONE FIGURE FOR ALL THE ACCOUNT'S APPS, AT EVERY REQUEST. A session
  may name any app, so nothing may be bounded per app name. At each request
  under any app, every OTHER app's row is priced from where it was last
  written up to this moment (`wire::unbilled`: every month that ended on
  the way as it ended, and the open one): what the account keeps under an
  app it never touches again goes on being owed. And AN ACCOUNT HAS AT MOST
  64 APPS AT A HOST (`wire::MAX_APPS`): the app's row is made with its first
  session. A NAME THAT IS DONE WITH GIVES ITS PLACE UP, by the host itself,
  when the account opens a session under a 65th name: the row of ONE app
  goes, the one written longest ago first, if the account keeps nothing
  under it (no byte, no block, no root; no relay credential was given
  under it, no permission taken) and it has used nothing since its last
  month was closed. The months that ended are closed first, and what they
  cost stays what the ACCOUNT owes (that figure is the account's, not the
  app's), so no money goes with a row; a row that keeps a byte or has
  anything of the open month to pay is never removed. Its sessions go with
  it. Only where none of the 64 can go is the 65th refused, 403
  `too-many-apps` ("this account keeps things at this host under 64 apps
  already"). (Chosen over a door the account calls: nobody has to know of
  it, and no page has to be made for it. The person is asked nothing and
  nothing is signed for it.) LIMITS: a name under which a root was ever
  stored, a relay credential given or a permission taken keeps its place
  (removing a root would look to the client like a host that went back);
  an account whose 64 names all did one of those stays at 64 at that host.
  Tried by `what_an_account_may_run_up_is_one_figure_for_all_its_apps`
  (a megabyte kept under one app raises what another app of the account is
  told it owes while nothing is asked under the first, and stops that other
  app storing; the 65th name takes the place of the oldest name that is
  done with, NOT of the older one that keeps a megabyte, nor of the one
  with relay bytes of this month to pay, nor of the one with a relay
  credential out; the sessions of the name that went are refused; with
  something to pay under every name the next is refused; another account
  not touched) and `a_row_nobody_writes_goes_on_costing_month_after_month`.
  NOT RUN BY A TEST: the closing of an ended month before a row goes (a
  chain test cannot cross a month; the closing itself is `step`, the same
  as at every write), and the root and permission clauses (within one
  month a name that stored either has moved bytes to pay for anyway).

While `owed > balance + grace`, reads (the account's own, and everybody's of
its public files) and relay credentials are refused with 429
`over-allowance`, carrying `X-Files-Owed`, `X-Files-Grace` and
`X-Files-Balance` WHERE THE REQUEST IS THE PAYING ACCOUNT'S OWN (its session):
whoever reads its public file with no session gets the 429 and no figure,
for an account's money is told to the account and the host only. STORING IS REFUSED THE SAME WAY (`POST /block`, and a
block pinned by its id; the library says `files-full`: seen live, an
account with the listed credit of 20,000 units was refused a 300,000-byte
block at one unit a byte). Releasing, root updates that adopt nothing new
by id, permissions and statements are never refused for it, and **nothing
is ever deleted for it**. This is also what bounds what a public file can cost its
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
  the statement, compares, and so can anyone it shows it to. WHAT THE
  CHAIN DOES CHECK is the account's own cap: the most this host may draw
  from it in one calendar month (`hosts.setCap`). With no cap a deposit is
  neither drawn nor counted: `Stats.balance` is 0 until the account sets
  one. See `Hosts/DESIGN.md`, part A.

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
or empty), sequence, bytes, files, time_ms, previous, blocks, set, delta }`, signed by the account
(context `x-files.Root.v2`; `blocks`, `set`, `delta`: the live set after
the update and the hash of its two lists, "The live set"). `sequence` is the last one plus one (1 first);
`previous` is `sha256(pssz(last Root))` (zeros first). The host checks that,
the signature, and that the root's block is stored; then answers
`RootAck { root, signature, host_time_ms, host_bytes, host_signature }`, its
key over `sha256("psibase/x-files/root-ack/v2" ‖ pssz(root) ‖ signature ‖
host_time_ms ‖ host_bytes)`. The client verifies it against the key on chain;
and verifies **both** signatures on any root it reads back. So neither the
host nor anybody between can hand back a root the account did not sign, or
claim an update was taken that was not. This pair is the hook for receipts
(`packages/user/Hosts/DESIGN.md`, part A).

### Who can configure a host

**Whoever can open the node's own UNIX socket, and nobody else.** The
operator's doors (`/config`, `/grace`, `/relay-usage`)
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

Whoever configures it cannot read the host's key and cannot give it one
(no door returns a secret and none takes one: the key is the node's
vault's, below), and naming another account gains nothing without that
account's `setKey` on chain; it can stop the host from being verified.

### The host's key is the node's vault's, and of nothing else

**The owner's rule:** every node-local service uses the node's vault, which
the administrator's passkey unlocks; a service that gets a private key from
anywhere else is doing it wrong. So `x-files` holds no private key and no
raw secret, makes none, and has no door and no row for one. The vault is
the node's (`rust/node/psinode/VAULT.md`), asked through the host function
`vault` (`doc/consensus/host-api.md`, section 17): a packed request in, a
packed reply out; the node puts `x-files.` before every name, so a service
reaches only its own. Everything the host does with a key goes through
five functions (`service::vault`, over `xfiles_wire::vault`) and nothing
else:

| function | the vault's name | what the vault is asked | used for |
|---|---|---|---|
| `locked()` | | `unlocked` | whether the vault is open |
| `signer(label)`, `public_key(label)` | `x-files.host` | `epoch`, then `spki` of THAT epoch (and of the next, while one is prepared) | the key the host publishes on chain (`hosts.setKey`) and shows at `/whoami`: P-256, the 33 bytes of the compressed point. The vault makes it at the first use |
| `sign(label, statement)` | `x-files.host` | `epoch`, `spki`, then `sign` of a 32-byte digest BY THAT EPOCH | r‖s with low s, over one of THREE kinds of statement and nothing else: the answer to a challenge (`ChallengeSigned`), the counter-signature of a root update (`RootAck`), a month's statement (`Statement`). Each has its own tag in what is hashed |
| `mac(label, bytes)` | `x-files.nonce` | `mac` (HMAC-SHA256 under a key the vault derives; nothing is stored) | the tag in the host's nonce (so a challenge costs no row) |
| `mac_sha1(label, bytes)` | `x-files.relay` | `secret` (a text an administrator typed in) | HMAC-SHA1 of a relay user name, computed here: the relay credential, the relay scheme's own hash, which the vault does not compute. The one secret the service is handed, because the relay is configured with the same one |

**Until 2026-12-13 there was a stand-in** (the node had no vault): a row in
the node's memory which the operator filled at `POST /unlock` with 32 bytes
and emptied at `POST /lock`, and a secp256k1 key made from them. The
stand-in, its row and both doors are deleted. Nothing takes their place:
a host is unlocked by unlocking its node, and its key is the one the
node's vault made. A host registered before that publishes its new key
(`hosts.setKey`); the old one verifies nothing.
**An x-files database of before that is not carried over**: the row went,
two tables took other numbers and the configuration row lost its key
field. A host of before installs anew (its accounts' blocks are stored
again by their clients; nothing but scratch hosts existed).

**For the landing note, the gaps as they stand.** (1) The database above is
not carried. (2) A rotation and the relay credential on a real vault are
not walked: each needs an administrator's passkey touch; they belong to
the production-mode walk. (3) NO PAGE SETS AN ACCOUNT'S HOSTS: nothing in
a browser calls `hosts.setMyHosts`, so the live walk of the Files page
plays the account's list through a twin account made by the command-line
tool. REVISIT, the next piece after landing: the Choose-hosts page, what
the account has used and paid at a host, and "Pay ahead" (all three are
in `Ipfs/ui/mockups/host-files.html` and nothing answers them yet).
With that page: A HOST'S COMING NOTICE IS SHOWN TO NOBODY. `setNotice`
has no event and no page reads `deposit.noticeNext` / `noticeFrom`, so
an account learns that a longer notice is coming only by asking the
query. Wherever the page shows a deposit it shows "notice becomes N days
on <date>", and `setNotice` gets an event then.
(4) AN APP'S PLACE AMONG AN ACCOUNT'S 64 AT A HOST IS GIVEN UP ONLY BY A
NAME THAT NEVER DID ANYTHING THERE: one under which no root was ever
stored, no relay credential given and no permission taken, which keeps
nothing and has nothing of the open month to pay. The reason: a root
taken away would look to the account's client like a host that went back
to an older state, and what a relay carried under a credential is
reported later, to that name. An account whose 64 names all stored
something stays at 64 at that host. (5) ON A RECALLABLE TOKEN THE TOKEN'S
ISSUER CAN MOVE A DEPOSIT (the ledger gives the issuer that right on
every address of its token unless the token is made unrecallable); a
deposit is safe from everyone else: only the Hosts service takes out of
it, on the host's claim or the account's taking back.

**A session ends when the account's key roots change.** The session's row
keeps the version of the roots its statement was checked under, and every
request reads the account's roots on chain (one row): another version, and
the token is a session no more (401; the client signs a new statement,
with the key of now). So an account that replaces its keys is rid, at
every host, of whoever held the old ones at once, not within the hour.

**Notice, and the limit that is known.** A notice is the time an account
waits, after `giveNotice`, before `takeBack`: it protects the HOST, which
goes on drawing what the account used until the deposit leaves. Its
length is the host's notice in force when it is given, and nothing later
moves its end. A longer notice waits out the one in force (seven days at
least) before it holds, so that an account that paid in under the
shorter one can still leave under it. `unregister` deletes the host's
row and leaves deposits, notices given and caps as they are; while the
account is no host it draws nothing and a notice to it waits nothing. A
row made by `register` has no notice in force and the seven-day default
waiting seven days, whether the host is new or returned (nothing
remembers which): registering never lengthens a wait at once. KNOWN
LIMIT. The host: one on a long notice can, by leaving and returning
(losing listing, domains, key and candidacy, and all notice for a week),
reach a longer notice with seven days' warning in place of its old
notice's length. The account: during those seven days it takes back at
once; one that does not look within them is then held to the new figure.
(Details: Hosts' `DESIGN.md`, "Taking it back".)

**Old review items that stay as they are at landing, each with its
reason** (the coordinator rules on these):
- H3, the question before a file is made public is the Files page's, not
  the plugin's or Home's: only the app's own page reaches the call
  (`own_page`), the order is signed in the plugin and the token never
  reaches the page. A question drawn by Home for a plugin (`host::ask`)
  is the next piece; until then script running INSIDE the Files page
  could make a file public with no question.
- M2, each read is one write on the payer's row: that row is the bill. A
  host that wants fewer writes batches them; not built.
- M6, `claimants` answers the first 20 accounts that claim a domain:
  twenty throwaway registrations can crowd the real host out, and then
  Home asks nothing and allows nothing (it fails closed: a nuisance, not
  a way in). Mending it is Home asking `claims(host, domain)` for each of
  the account's own hosts, which needs a call the Hosts plugin does not
  have.
- (M7 is mended, both halves: a host's longer notice holds only from
  the notice in force, and never less than seven days, after it was
  said, so nobody who paid in is caught by a wait it could not see; a
  new host's row has no notice in force and the seven days waiting a
  week, so that a host cannot get a longer wait at once by unregistering
  and registering again; and
  `setKey` refuses 33 bytes that are not a point of the curve, and every
  change of a host's key is a `keySet` event, read by `keys(host)`.)
- M9 (S6), a file's bytes cross from the page to the plugin as hex text:
  that is the form bytes have in every call a page makes of a plugin
  (the shared protocol, `common-lib/src/client-plugin.ts`), four
  megabytes a part at most. Handing a buffer over is a change in the
  supervisor's call path, not in this app.
- (M11 is mended: `/v1/account` tells a session its own app's use and
  one total for the account; app by app it tells only the Files app's
  session.)
- M15, a review needs no use of the host: the registry cannot see use
  (it is at the host's node). A review tied to a deposit drawn on is the
  mend, and it is a design of its own.
- The `is_live` clause in the copy rule cannot be failed by a test alone:
  a pin that is not live is always kept with `open` 2 and is not among
  the rows that rule reads. It stays as a second guard.

**A rotation is the vault's, in two steps of an administrator** (`prepare`,
`activate`), and the host follows it without being told:
- every signature asks the epoch first and is made by the key of that
  epoch, by name. If the administrator activates the next key between the
  two questions, the vault refuses the old epoch and NOTHING IS SIGNED (the
  request is answered 503 and asked again); a signature is never made by
  another key than the one the same request read;
- `GET /config` shows `key` (the key that signs now), `epoch`, `next_key`
  (while one is prepared: the key to publish next) and `published`:
  whether the key ON CHAIN for the host's account is the key that signs.
  Not the prepared one, and not "some key of this vault". A host for which
  it is false can be verified by nobody, and its operator sees it there;
- the order for an operator: prepare; activate; publish the new key
  (`hosts.setKey`). Between the last two the host answers and no client
  believes it (clients verify against the chain). Publishing first has the
  same gap on the other side. There is no time at which both keys verify:
  one key per host (`host-keys` is not built).
- THE ROOTS STORED BEFORE THE ROTATION ARE SIGNED AGAIN. A client takes a
  root it reads back only with the host's signature by the one key on
  chain, and signs no new root without the last one, so a stored root left
  as it was signed would be lost to its account for good. Where a root is
  handed out (`GET /root`, `/stats`) and its signature is not by the key
  that signs now, the host signs the same statement again (the root, the
  account's signature, the host's time and bytes OF THEN, nothing changed)
  with the key that signs now, stores that in place of the old one (only
  over the very one it read) and answers it. One signature per stored root
  per rotation, at the first reading; none while the key is the one that
  signed it. With the vault locked the stored one is answered as it is.
  The host says nothing new by it: it took that root then and holds it.
  Tested with the played vault rotating (the wire's
  `a_stored_root_is_signed_again_by_the_key_that_signs_now`: left as
  signed, signed again for every reading, the time or the bytes changed,
  and a signature with the vault locked all fail there); the chain test
  reads a root with the vault locked and unlocked and the key unchanged.
  THE TESTER'S VAULT CANNOT ROTATE, so the service's own storing of the
  re-signed root is not run by a test: it goes to the production-mode walk
  with the rotation itself.

**What a locked vault, or none, means at each door.** Never a crash and
never a key of the service's own: the vault's reply says why (`"the node's
vault is locked"`, `"the node has no vault yet"`), and the host answers
its own caller in words.

| door | with no vault, or a locked one |
|---|---|
| `GET /ping` | answered |
| `GET /whoami` | answered, with `key` EMPTY: such a host proves nothing |
| `POST /challenge`, `POST /session` | 503, `X-Files-State: locked`, `Retry-After`: no new session opens |
| `POST /root` | 503 `locked`: no root moves (the counter-signature is the host's) |
| `GET /statement` | 503 `locked` |
| `GET /ice` | 503 `locked`. (With the vault OPEN and no `x-files.relay` in it: 503 `no-relay-secret`, a word of its own) |
| blocks, reads, `/stats`, `/account`, permissions, for a session already open | answered: they need no key |
| `/config`, the operator's | not answered: the node has an administrator only while its vault is open (401). Should the vault give no key to an administrator all the same: 503 `locked`, as the other doors, and nothing is set |

- A copy of the node's data directory holds nothing of the host's that
  signs but the vault's own file, which opens only with an administrator's
  passkey.
- **After every start the node is locked** until an administrator signs in
  (or, on a developer's own node, the development secret is in its
  environment).
- **RULED, NOT YET IN THE NODE (psinode-rs first, the C++ node after):
  every node needs a key and does nothing until it has it.** A node with no
  vault, or a locked one, will answer ONLY x-admin's host. From that commit
  on `x-files.<domain>` is UNREACHABLE on a locked node: none of the doors of
  the table above answers, `/ping` and the reads of open sessions included,
  and a client sees a refused request, not `X-Files-State: locked`. A client
  must take "no answer from this host" as "try later", never as "the files
  are gone". When the node does this, the table above is rewritten to it.

**How this is tested.**
- `xfiles_wire::vault` against a PLAYED vault that keeps the documented
  contract (`wire/src/tests.rs`), each shown failing against the fault it
  names: a locked or absent vault taken for an open one; a reply's error
  not read; the epoch ignored when signing (after a rotation the signature
  is then another key's than the one shown); the epoch ignored when the
  next key is read; a rotation not published shown as published. The
  request and the reply are held to the two byte strings both nodes fix,
  and a public key to one read from a real node's vault.
- In psitest (`service/src/tests.rs`), whose test chain has NO vault until
  the test asks (`Chain::unlock_vault`, `lock_vault`, `set_vault_secret`;
  psitest-rs only; a test chain is an administrator, who installs and
  configures the service, only once its vault is open): one test walks the
  service with its keys and without them at the doors (the vault locked
  under it, unlocked, locked, unlocked again with the same key; a key on
  chain that is not the vault's is not "published"; the tester has no gate
  of the node's, so this is the service alone, not what a visitor of a
  locked node gets), one the relay credential (no
  secret in the vault, a secret under another label, the secret set, the
  vault locked, the secret changed, the secret removed; no secret answers
  `no-relay-secret` and a locked vault `locked`, never the same), and every other
  chain test opens its sessions with the key of the test vault, read from
  `GET /config`. The key is new with every chain: no test expects a fixed
  one. Each of the two shown failing against: "locked" always answered
  false; a key published whenever some key is on chain; a credential made
  with no secret; with another label's secret; with the vault locked; a
  door showing a key that is not the vault's. A source test holds the
  service to naming no key-making function anywhere and asking the vault
  only inside `service::vault`.
- ALL ELEVEN CHAIN TESTS RUN IN ONE PROCESS and pass (2026-12-13, on
  bytemaster/head aa02b80d71 merged, psitest-rs built from it: each forked
  test chain has a vault of its own, and the tester's `unlock_vault` /
  `lock_vault` / `set_vault_secret` are real in a wasm test). Before that
  fix a later test's new chain could be answered by an earlier chain's open
  vault, and the tests passed only each in a process of its own.
- NOTHING OF THE NODE'S IS CARRIED HERE ANY MORE: the copies of rust-d9's
  two psitest commits that this branch held while head had not got them
  (07f3f20033, 2e5e18ece9) and an own fix of the tester (e6723d5163) are
  each reverted by a commit of its own (71ce3e4d51, 3ddd7b3aea,
  5f2eb17461), and head's own (78cfe8095f, 91ac0ea0ed) came with the
  merge. What this branch still has in `rust/psibase/src/tester.rs` is
  `Chain::install_local` alone (a node-local package installed on the
  simulated node, as `psibase install --local` does on a real one).
- ON A REAL NODE (psinode-rs of bytemaster/head b61362a3b4, a new chain,
  2026-12-13): the host's key was the one the node's vault made (`GET
  /config`: epoch 0, published after `setKey`), and the live walks and the
  walk from a browser passed with it. The node restarted WITHOUT its
  development secret: `/ping` answered, `/whoami` with an empty key,
  `/config` said `locked: true`, `"the node's vault is locked"`, and a real
  client opening a session was told `locked` in words (503); the node's
  log had no error. Restarted with the secret: the same key, still
  published.
  Again on head aa02b80d71 merged (node, test node and command-line tool
  built from it; A NEW CHAIN, booted by the same recipe as before: boot
  `DevDefault` with no key, then `install --local XFiles` after the boot;
  the two boot changes of that head asked for no change, since x-files was
  never in the boot set): both Rust live walks, the browser walk of the
  plugin's calls, and the walk of the page's own buttons (below).
- SHOWN ON A REAL psinode-rs, on a chain made anew from this tree (Hosts
  with a claim as its event, x-files with sessions bound to the key
  roots): (1) THE OPERATOR'S DOORS ARE REFUSED OVER TCP. `/config`,
  `/grace` and `/relay-usage` (and the same under `/v1`), GET and POST,
  plain and with `Forwarded`, `X-Forwarded-For` and `X-Real-IP` headers
  that claim the machine itself, over https to the node's listener: 403
  (404 under `/v1`), sixty requests, none answered; the same POST that
  TCP was refused is then taken on the node's own socket and taken back
  (scratch `notes/doors-tcp.sh`, which exits 1 if one answers). (2) HOME'S
  QUESTION GOES WITH ITS ACCOUNT: the Files page's own "Allow" press, the
  question up with its buttons held, a sign-out in a second tab 0.2 s
  later: the question and its "Allow" are gone at once, nothing was sent
  to the host (scratch `e2e/home-question-account.mjs`; with the old
  behaviour planted in `takeSettings` the walk fails, the "Allow" being
  still there). (3) The page's buttons (14 lines), the live set (15
  lines) and both Rust walks again, all passing.
- NOT WALKED ANYWHERE: a rotation on a real vault (prepare and activate
  need a passkey touch; only the played vault rotates), and a relay
  credential on a real node (a typed secret needs a touch too).
- x-files runs on the Rust node only: the C++ node has no vault.

### The node's owner

`POST /config {"account": "<host account>", "quota": <bytes kept per account
and app; 1 GiB if never set>, "relay": ["stun:…", "turn:…", "turns:…"], "window_ms": <how long a block no
root update adopted is kept; a day if never set; an hour or more>,
"test_window": <true: a host for tests, any window, said as `test-window`>}`
(all but `account` optional; `"relay": []` ends the relay) → `{account, key,
epoch, next_key, published, quota, relay, window_ms,
test_window, disk: {files, bytes}, billed: {blocks, bytes}}`; `GET /config`
the same. `disk` is what the node holds
(distinct files, after dedup), `billed` what accounts are charged for (a
block two accounts keep is one file and two billed blocks); both count from
the install. `key`, `epoch`, `next_key` and `published` are the
node's vault's word, above. (What an account may use before paying is not
set here: it is `credit_limit` in the host's listing.) The relay's secret
is typed into the node's vault by an administrator (`x-files.relay`); no
door of this service takes or answers it.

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

- **A page** reaches only the file calls `hosts_handler!` exports
  (`xfiles_client::page_files`; listed under "The Files page through
  its plugin"). The gate is built in and is not the exporting app's
  choice: the app's OWN page, on a chain of calls that page started;
  another app's page or plugin, the host, a call with no page: refused,
  each method, before anything is read or made. This is the surface of
  **Files** acting on the person's own files. A PAGE IS HANDED NO SIGNED
  BODY, NO KEY AND NO LIST TO SEAL: it hands parts and names, and gets
  plain parts and the list of files back.
- **An app's own plugin code** (Chat's history, Mail's attachments) links
  the crate and calls its Rust functions (`store`, `logs`, `files`,
  `sign_permit`, `host_root`, `named`). No page reaches them: a page
  reaches only what that app's plugin chooses to export as its own
  methods. They ask the person nothing: the person already pressed in
  that app (deleted a message, left a chat), and a log that rewrites and
  releases its own segments is the app's logic.

REMOVED (2026-12-13): the page methods from when a page posted to a host
itself (`host_hello`, `host_listed`, `host_open`, `host_seen`,
`seal_keys`, `open_keys`, `tree_open`, `tree_root`, `permit_body`,
`host_statement`). No page called them once the page stopped contacting
hosts. The functions they wrapped are the library's own and stay (the
store calls them); their tests are `client/tests/in_plugin.rs`, reached
by an interface that exists in that test only. With them went the
"120 keys in ten minutes" question: a page is handed no content key any
more.

THE PLUGIN ASKS ITS OWN PAGE NOTHING (`doc/src/specifications/
app-architecture/client-plugins.md`, "Asking the user": "The user's own
app acting on its own service asks nothing"; the owner, 2026-12-13: "you
never have to ask your own app to do something when you are in it").
Before, replacing, removing and making public were each a `host::ask`
of the plugin's; a browser's client declines that call, so none of the
three could be done from a browser. They are gone.
- **The Files PAGE confirms** replacing (a file put or copied where one
  is kept), deleting and making public, in its own UI, with the file
  named, before it calls the plugin: `Ipfs/ui/src/lib/host-files.ts`
  (the only place in the page that has those calls; each is made after
  `confirm` answered `true`) and `components/confirm-sheet.tsx`. Its
  test presses the real sheet over a plugin that records its calls, and
  was shown failing against: the confirm skipped; the call made before
  the answer; closing the sheet taken as yes; a folder made public
  unasked.
- **A request from ANOTHER app is shown by the app that owns the data,
  in its own view** (`host::present`, then the owner's `approve.html`
  in the dock), as Files does for an app's folder
  (`Ipfs/client-plugin/src/apps.rs`). NO OTHER APP REACHES THE CALLS OF
  THE HOSTS INTERFACE: each is for the app's own page only (`own_page`).

**What a Files page that runs hostile code can and cannot do** (a preview
that runs script; it IS the own page, so the gate passes). It can read
the list and the plain bytes of any file the person could open (part by
part, through the plugin), store new files, and copy by pin what the
account may read. IT CAN ALSO replace or remove a kept file, make one
public at the person's cost, and share one with anybody: the page's own
confirm is drawn by the page, so code running in the page can press it
or go round it, and the plugin asks its own page nothing. THIS IS BY
DESIGN and its cost is stated: nothing drawn by the client stands
between Files' own page and the person's files at a host. What holds is
that Files' page runs no foreign script (a preview of a file that runs
script must not run in the page's own origin). It still cannot get
anything signed for a block, a root or a level of its choosing beyond
what those calls do, and it holds no session token and no key. What still leaves the page, if it may talk to anybody, are the
bytes it could read: that is the page's allowed destinations (`Who may
call a host`).

**What a page of another app can cause** (an app whose plugin uses the
Rust store for its own space, with no page methods of this crate
exported): ONLY WHAT THAT APP'S PLUGIN EXPOSES AS ITS OWN METHODS. If
Chat's plugin exports "delete this message", a Chat page that runs
hostile code can delete messages, as it could without a host; it holds
no session token, no content key and no signing call, and cannot name a
block, a root or a permission.

**Two devices.** A root order and a permission order are each signed at
the root the signer read, and the host takes them only while that is its
root. After another device moved the root the host answers 409 and
applies nothing; the client reads the root again, makes its change to
THAT list, and signs anew. THE HOST NEVER WORKS OUT "what is unnamed
now": it cannot read the list.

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

**Moving the root with two writers** (`xfiles-client`, `store`; `files` does the same for Files' tree): a writer that is refused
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
replaced snapshot) are RELEASED IN THE ROOT UPDATE that stops naming them
(`Logs::commit` computes the two lists from the manifest before and
after), and the host frees them at once where no other account keeps
them. Nothing waits in the device's memory to be dropped.

*A merge that stops.* Before the root moves: nothing changed; the block it
stored is the very block the next try stores, and the host frees it by
itself after its window if it is never adopted. After the root moved: the
merged tails and the top block before are released by that very order, so
a device that goes away then leaves nothing behind ("The live set").

*Why not append at an offset.* The cheaper design for the person is a host
door that takes "the root before, and these bytes added to this block":
an append would send its own bytes and nothing again. It was not chosen
now because it is a new host operation with a new thing for the host to
get wrong: a block is its content id today, checked by anybody; a block
grown in place has an id only its whole content gives, so the host must
rehash (or keep a running hash state, per open block, across restarts),
the client must still be able to check the result without the bytes, the
two-writer rule and the live set must cover a block that changes, and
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

A dedicated key: P-256, made and kept by the node's vault, 33 bytes
compressed in the `hosts` row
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
below exist, with nothing kept beside the one path: Home's own list of
approvals (`hosts` in the account's settings, which the supervisor's list
replaces). (The TypeScript client of a host and its `directTransport`
are REMOVED: below.) The Files page stores through its plugin's Rust
store, as Chat does.

REMOVED (2026-12-13), with nothing kept beside the one path:
- the library's stores "as a page in the dock has them" (`liveStores`)
  and its transport through Home (`homeTransport`);
- THE DOCK'S OWN REQUEST TO A HOST: `dock.hosts.fetch` in common-lib, and
  in Home `askHost`'s `fetch` with its request shapes, its development
  ports (`home.dev.host-ports`) and their tests. The dock makes no request
  to a host any more. `dock.hosts.allow`, the question, stays.

HOME'S QUESTION, AS IT IS NOW (`askHost`, `hosts-core.ts`): only after a
press, only for the app in front, only for a domain the Hosts registry
has, AND ONLY WHERE A HOST THE ACCOUNT ITSELF LISTS REGISTERED IT (the
registry's `hosts_of` for the signed-in account, its first sixteen:
`ownHosts`). A registered host the account does not list is answered
`not-your-host` and no question is drawn; a list that cannot be read is
no list. Walked headless on the scratch nodes (both cases). "Allow" still
writes only Home's own list of approvals, which nothing reads for a
request any more: it is where the dock's call to the supervisor's list
goes when the supervisor takes it (below).

THE TYPESCRIPT CLIENT OF A HOST IS REMOVED (`HostStore`, the seam with
`directTransport`, `DeviceStore`, `Transfers`, the played host, and its
walk from Node). It spoke the protocol of before the live set, which no
host answers. There is no TypeScript signer of root orders and no second
client: the client of a host is the Rust library, and
`client/tests/live.rs` against running nodes is the live proof. That walk
covers today, on the head C++ node and on head's Rust node (psinode-rs
of bytemaster/head be3028db54, 2026-12-13): one host's session, blocks, roots,
logs, the live set with its repair, the window (two seconds, at a test
host) and a ranged read of a block. THE SEVEN CASES BELOW WERE LAST SHOWN
LIVE BY THE REMOVED CLIENT, BEFORE THE LIVE SET; each is the Rust live
walk's to show again, and until it has, it is NOT SHOWN LIVE SINCE THE
LIVE SET (each is still covered by the service's chain tests where those
reach it):
1. a SECOND host outside the network: a file moved from one host to the
   other, checked by content id, and each host refusing what is the
   other's (a session, a statement, a challenge answered by an impostor);
   NOT SHOWN LIVE SINCE THE LIVE SET.
2. READ LEVELS: a file made public and read with no session, by ranges; a
   file for signed-in accounts and for listed readers, read by another
   account, and refused to one not listed; who is charged for each.
   SHOWN LIVE 2026-12-13 on the head C++ node and, with who pays as it
   is now, on head's Rust node (below).
3. STATEMENTS: the open and a closed month, the digest, the charge
   recomputed from the statement's own numbers and the prices on chain;
   NOT SHOWN LIVE SINCE THE LIVE SET.
4. WHAT IS LEFT: `Stats` with `owed`, `balance`, `grace`, `left`; reads
   refused at the limit and allowed again.
   SHOWN LIVE 2026-12-13 on the head C++ node and, with who pays as it
   is now, on head's Rust node (below).
5. DEPOSITS: the account's transfer, nothing counted before the cap,
   `setCap`, a claim over the cap and over the balance refused, a claim
   naming the statement's digest, notice and taking back.
   SHOWN LIVE 2026-12-13 on the head C++ node and on head's Rust node
   (below) BUT FOR TWO PARTS,
   which are NOT SHOWN LIVE SINCE THE LIVE SET: a claim naming a real
   statement's digest (the walk's claims name none), and taking back
   after the notice has run out (the walk shows it refused before).
6. THE RELAY: a credential asked, checked against the secret, the 30 an
   hour limit, and (with the real coturn) bytes relayed counted in the
   statement;
   NOT SHOWN LIVE SINCE THE LIVE SET.
7. THE OPERATOR'S DOORS over the node's socket: `/grace`, `/config`,
   and that TCP is refused them.
   NOT SHOWN LIVE SINCE THE LIVE SET.
(Copying to the device's own folder had no Rust counterpart and went
with the client: no page used it.)

CASES 2, 4 AND 5, AS SHOWN (`client/tests/live.rs`,
`read_levels_and_what_is_left_at_a_real_node`, with `XFILES_LEVELS`;
three new accounts, over the node's socket; first on the head C++ node,
and with the charges below on head's Rust node, psinode-rs of
bytemaster/head be3028db54: the charges of a signed-in reader of the
public block were never walked on the C++ node). The
host's prices are set for the walk to one unit a byte moved and nothing
for storage, so that what an account owes is EXACTLY the bytes it was
sent, and each bound is tried one unit under and at it. Each line is one
a wrong host would fail:
- four blocks adopted in one root order, each with its level (`share`):
  public, signed-in, listed for one reader, the owner's alone;
- with no session: the public block whole, and its bytes 1000-1099 with
  `Content-Range`; the other three 401;
- the listed reader, signed in: the signed-in and the listed block; the
  owner's own 404. An account not listed: the signed-in block; the
  listed one and the owner's own 404;
- the account not listed, signed in, reads the PUBLIC block: sent, and
  charged to IT;
- charged: the owner `public_out` 300,100 (the block and the 100 bytes,
  both read with no session) and no `bytes_out`; the listed reader
  600,000; the other 600,000 (the signed-in block and the public one);
- an account with no figure of its own has the host's listed
  `credit_limit`; the node's owner sets another (`/grace`, the socket);
- grace one unit under what is owed: 429 `over-allowance` with
  `X-Files-Owed`, `-Grace`, `-Balance` as computed, no block sent, and
  `owed` unchanged by the refusal; the owner's PUBLIC block is refused
  to that reader the same (it is the reader's own read) with neither
  account charged, and is sent with no session, charged to the owner;
  grace at what is
  owed: allowed, and owed grows by the block;
- a deposit is not counted before the account sets the host a cap
  (`balance` 0, still refused); with the cap, a deposit one unit short
  of what is owed is refused and one unit more is allowed;
- the host's claim one unit over the month's cap is refused and draws
  nothing; the cap itself is drawn; one unit more is refused; what was
  drawn is off both `owed` and `balance`;
- with the cap raised, a claim one unit over what the deposit holds is
  refused, and all of it is drawn;
- under notice nothing is counted (refused at once); taking back before
  the notice has run out is refused; the notice cancelled, it is counted
  again.
NOT IN IT: storage charged over time (the storage price is nothing in
the walk), and a second app of the account.

FROM A BROWSER, AS SHOWN 2026-12-13 (headless Chromium; every line below
first on the head C++ node and then again, all of them, on head's Rust
node: psinode-rs of bytemaster/head be3028db54 at
`https://psihosts.localhost:8840`; two new accounts made by the invite page, each with the Files page
open in Home and the Files plugin of this branch; the walk is
`files-live-set.mjs` of the scratch notes, not in the tree). WHAT IS
PLAYED: the calls a button of the page would make are made from the
page's own frame through its own connection to its plugin (the page has
no button for a host's files yet, so THE PAGE'S OWN CONFIRM IS NOT IN
THIS WALK: it is tried in `Ipfs/ui`); the page's question to the dock is
posted by a button the walk puts there, pressed by a real pointer press,
as Home's "Allow" is; and Home's question to the registry about the
account's own hosts is answered for a twin account that lists the host
(NOTHING IN A BROWSER SETS `hosts.setMyHosts` YET). The person's press of
"Publish my keys" in the account panel is real, and NEEDED: a new
account has no key roots, and `put_begin` answers `no-roots` until then.
Each line is one a wrong host would fail:
- a file of 1,000,000 bytes stored: the list at the host names it with
  the id the plugin computed, and its part reads back as the bytes sent;
- REPLACED by other bytes of the same length: straight after `put_end`
  the owner's count of the host's disk is what it was after the first
  store, to the byte (18 files, 3,519,895 bytes, both times): the old
  block went with that one root update, and nothing more was sent;
- another account names the file by its ids under a path of its own
  BEFORE it is shared: `not-stored`, and its list does not have it;
- shared with that account alone, the same call is taken: its device
  sent the host 894 bytes in three requests for the 1,000,000, the disk
  grew by 230 bytes, and it reads the same bytes;
- MADE PUBLIC: with no session (the node's socket) the file was refused
  before (401) and is sent whole after (200, 1,000,000 bytes); taken
  back, refused again;
- REMOVED by its owner: gone from the owner's list, the other account's
  copy still reads and the block is still on the disk; removed there
  too: the disk is one file and 1,000,165 bytes less, at once.
NOT SHOWN FROM A BROWSER: a file larger than one block (an unsealed file
is one block for now, and only an unsealed file is copied by pin).
A FAULT THE BROWSER FOUND that nothing native had: the Files plugin could
not state its schema (two types named `Upload`) and never started; every
call of the page was answered "unreachable". `Ipfs/client-plugin/tests/
files.rs` now asks the plugin for its schema.

**PLANNED, not this package's now (the app-keys design):** a host checks
an account's signature against the account's OLDER key roots (key-roots
`set`, the `sig` root), and stays so: nothing in the new per-app rows
signs yet. Publishing them will need no press of its own: the
supervisor will carry key-roots `set` on a transaction the person
already makes (for Files: saving their hosts), and Home's "Publish my
keys" row goes then. When per-app signing lands (that design's 9A),
x-files moves to the statement key and `set` goes away whole.

**What is missing, and is not this package's to build (the supervisor's):**

1. *(Built: "The dock's call", below.)* The dock's "Allow" writes the
   supervisor's list, Settings reads it and takes a line back, on the
   dock's own channel `dock/<app>`. No app's page and no plugin can.
2. **A development network.** `/outside.html` connects to `https:` only.
   Settled: no `http` exception; a development network is served over https
   with a development CA ("Trying it"). The x-files walks run that way; the
   supervisor's path itself is still proven only against a played host.

### The dock's call to the supervisor's outside list (BUILT, both sides)

The supervisor's side and its own word on it: `packages/user/Supervisor/
OUTSIDE-HOSTS.md`, "The dock's three actions" (`ui/src/host/outside-dock.ts`).
The dock's side: `Home/ui/src/carry.ts` (`outside`), `hosts-core.ts`
(`hostOf`, `linesOf`, `hasLine`, `allowStep`), `main.ts` (`askHost`,
`answerHost`, `hostRows`). THE DOCK KEEPS NO LIST OF APPROVALS OF ITS OWN:
whether an app has a host is the supervisor's `outside-list` each time it
is asked, "Allow" is `outside-add`, "Remove" in Settings is
`outside-remove`. ONE RULE FOR EVERY HOST: under the network's root or
outside it, a host needs its line, and the dock asks about either the same
way (it says "It is outside <network>" only of one that is). As built
beside what was proposed: the supervisor reads who is signed in itself (the
message names no user); "a page of that app is open" is asked for an ADD
only (a list and a remove need none; the dock's own app needs none);
`too-soon` is checked before "it is there already"; one more refusal word,
`unavailable` (the browser refused the storage the list is in); a message
whose `id` is not a number is dropped unanswered. The dock's ids for these
come from the same counter as its `call` ids, so none meets a pending call
on the same channel.

It is on the dock's own channels only: messages of the dock's top page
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
`host-allowed`. Any refusal: it tells the app `allowed: false` with the
supervisor's `why`; nothing is kept. No answer in 20 s is a refusal
(`no-answer`). Settings lists `outside-list` of
each app and removes with `outside-remove`. A "Don't allow" is a line of
the same list, written refused (`outside-refuse`; Supervisor
OUTSIDE-HOSTS.md): it allows nothing, and nothing about hosts is in the
account's settings.

**What the browser enforces, and what code enforces.** The browser: no page
but `/outside.html` connects to a host. Code, in one place: `/outside.html`
checks the list. Code, before a line is on the list: the dock's question
(registry, press). What a host is sent once it is on the list is the app's
plugin's doing: only to a domain it verified (the two-way binding above).
Not enforced by anything: that a registered domain is controlled by the
account that registered it (the registry takes any account's claim); the
plugin's challenge is what shows that the node at the domain holds that
account's key.

## The Files page through its plugin: how bytes cross (A FIRST PART BUILT; the rest PROPOSED)

BUILT (`xfiles_client::page_files`, exported by the Files plugin's
`ipfs.hosts` through `hosts_interface!("ipfs.hosts", files)`; only the
Files app's own page may call; `client/tests/page_files.rs` against the
played host, the requests leaving by `host::outside`): `mine()` (the
hosts the signed-in account chose, in its order, one line `{account, name,
domain}` for each domain a host claims; read from the Hosts registry on the
person's own node, no host contacted; an account on the list that is no
longer a registered host, a row answered under another account's name and
a claim that is no domain have no line), `files(domain)`,
`put_begin(domain, path, size, sealed)`, `put_part(upload, index, bytes)`,
`put_end(upload)`, `put_abort(upload)`, `get_part(domain, path, index)`,
`remove(domain, path)`, `copy(domain, entry)`, `share(domain, path, read,
readers)`. As built beside the table
below: the place is a host's domain; parts are handed IN ORDER, one at a
time; an upload lives in the plugin's memory, so one that is cut off
begins again (`have` is always 0; what it had stored the host frees after
its window); an unsealed file is one block (1,040,000 bytes) at most; a
file over 2,040 parts is refused in `put_begin` with the sentence below;
the plugin asks its own page nothing: THE PAGE asks the person before a
file of the same name is replaced, before a removal and before a file or
folder is made public (`Ipfs/ui/src/lib/host-files.ts`, the one place the
page makes those calls from); `copy` is a copy by pin
of an UNSEALED file whose entry the page hands over, with no bytes sent.

THE FILES PAGE SHOWS A HOST'S FILES (`Ipfs/ui/src/components/host-view.tsx`,
wired into `app.tsx`; tried in `host-view.test.tsx` over a played plugin
and a played dock, and drawn over dummy hooks by `mockups/shipped.html`):
under "Kept at your hosts" each host of `mine()`; a press shows that host's
files in place of the network's. Before anything is asked of the plugin
the page asks the dock whether Files may reach the domain
(`dock.hosts.allow(domain)`), and Home asks the person only on their press
of "Allow <domain>". A file's row says whether it is sealed and, apart from
that, who the host hands it to; Download, Replace… (at the same name,
sealed or not as the file there is), Share… (the four levels; public is
asked once more), Delete (asked first); "Upload files" seals unless the
person unticks the box.
WALKED LIVE BY ITS OWN BUTTONS (2026-12-13, psinode-rs, headless; every
claim checked against the host: the node owner's count of its disk, and a
read with no session over the node's socket): the side list names the one
host the account chose; with the host's view open and not yet allowed, no
request had left for the host, nor while Home's question was up; after the
press on Home's "Allow" the list was read; a file chosen with the box
ticked was stored sealed and one with it unticked unsealed; "public" was
refused to a reader with no session before, while the page's question was
up and after "Cancel" (401), sent whole after "Make public" (200), refused
again after "Only you"; "Replace" left the host's disk at the same count
and bytes with other content under the same name, and Download handed back
the new bytes; "Delete" kept the file on "Cancel" and took it off the disk
at once on the second button. PLAYED in that walk: the account's list of
hosts, through a twin account (no page sets it). NOT IN THE PAGE YET, because nothing answers them:
what the account has used and paid at the host, "Pay ahead", choosing
one's hosts (`hosts.setMyHosts` has no page), a folder's own level, a
folder to upload into (an upload is named at the top), copy by pin.
NOT BUILT: resume, parts in any order or several at once, `stat`,
`copy`/`move` between places with `job`, a sealed copy. The page-facing signing methods of before (`tree_root`, `host_open`
…) are removed.

Files' page reaches no host for a file's bytes today. The direction
proposed: the page asks its plugin for FILES, and
the plugin's Rust store (the one Chat uses) talks to the host through the
platform's way out. The one real question is how a large file crosses
between page and plugin, since an exchange with a plugin is capped at
1 MiB each way and neither side may hold a whole file in memory.

**A file crosses in parts of at most 1 MiB, one call a part, the page
pulling or pushing.** A part is what a host's block already is, so nothing
is cut twice.

| Call (the Files app's own page only) | Takes | Answers |
|---|---|---|
| `put_begin(place, path, size, first_part_sha256, sealed)` | where and what | REFUSED HERE, before a byte is sent, where the file is over what one root update can name (2,048 parts, 2 GB): the page says "This file is larger than 2 GB. A host cannot take a file that large yet." at the moment it is chosen, not after hours of upload. Else `{ upload, part_size, have }`: an id, the size of a part, and how many parts the place holds already (a resumed upload: the plugin kept its list of parts in its own table, keyed by place, path, size and that hash) |
| `put_part(upload, index, bytes)` | one part, at most `part_size` | `{ stored }`: sealed where the file is sealed, stored, its id kept in the plugin's list. Any order; the same index again is the same part |
| `put_end(upload)` | | `{ cid, sequence }`: the file's top block written, the list of files moved to name it, the plugin's list of parts forgotten |
| `put_abort(upload)` | | nothing is sent: parts no root update adopted are freed by the host after its window |
| `stat(place, path)` | | `{ cid, size, parts, sealed, read }` |
| `get_part(place, cid, index)` | | one part's bytes, checked against its id and opened where sealed. No state: any order, again after a failure |
| `copy(from, to, path)` / `move(...)` | two places | `{ job }`. Between two hosts the plugin carries the parts itself: no byte passes through the page |
| `job(job)` | | `{ parts_done, parts, state }`; the plugin also says `changed` on its event channel when it moves |
| `cancel(job)` | | stops it; what it had stored at the destination and no root adopted is freed by that host after its window |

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
- The plugin asks the person nothing: making a file public is asked by the
  page before it calls (the confirm sheet), never per part.
- GONE WITH THIS: the signing methods a page reaches now
  (`hosts_handler!`) and Home's fetch for an app. The content-id code
  stays in TypeScript: it touches no host.

Not known until it is built and measured: what a part costs crossing page,
supervisor and plugin twice (each crossing may copy 1 MiB), and so what
speed an upload reaches (the removed TypeScript client reached 40 to 50
MiB/s on one machine). If that is poor the cure is the supervisor
handing the plugin a part by reference, not a larger part.

## The live set: the host frees by itself (RULED 2026-12-13; BUILT: wire, service, library, plugins; it replaced the sweep)

THE OWNER'S QUESTION: "why doesn't the host do proper reference counting
on each block and auto free when ref goes to 0?" Before this it could not: what a root names is sealed, so the host
counted only pins per account, and a pin went only by a signed drop that
a device might never send. THE ANSWER: the account TELLS the host what
each root move names and no longer names, in the root move itself. The host then knows, for each
(account, app), which of its blocks are LIVE, without reading anything
sealed, and frees the rest by itself. The client's sweep, the drop order
and their doors go; nothing of them is kept beside this.

**What the host keeps.** Each pin (account, app, block) is in one of two
states:

- STORED: the bytes arrived (`POST /block`), no root move has named the
  block yet. It has a time after which the host frees it (`free_at_ms`:
  its storing plus the host's WINDOW; the answer to a store says the
  block's `free_at_ms`). The window is the host's published setting
  (`/whoami`), 24 hours unless the operator set another, and NEVER UNDER
  ONE HOUR: the host refuses to be set lower, and the library refuses to
  store at a host that publishes less (`window-too-short`). Only a host
  its operator SET UP FOR TESTS takes a shorter one: the operator's
  setting `test_window` (over the node's socket, as all of `/config`),
  which the host then says to everybody as the feature `test-window` in
  `/whoami`. (A setting and not a separate build: the chain tests run
  the one service that is shipped. A real client refuses such a host.)
- LIVE: a root move adopted it. It stays until a root move releases it.

and for each (account, app), beside the root: the number of LIVE blocks
and a 32-byte SET VALUE, the XOR of `sha256(block id)` over the LIVE
blocks (order does not matter; adding or removing one block is one XOR).

**One signed order.** `POST /root` takes
`RootOrder { root: Root, adopt: [ids], release: [ids], share: [Share],
signature }` (`share`: who may read what it adopts; "Who may read a
file"). The
signature is the account's key in the app over ALL of it. `Root` is as
today (sequence = the one held plus one) with two members added: `blocks`
(how many blocks the new root names) and `set` (the set value of what it
names, which the client keeps as it goes: the old value XOR each adopted
and each released id's hash). The host, in ONE transaction of its
node-local database, all or nothing:

1. `sequence` is not the next: 409, as today. Nothing is applied.
2. every id in `adopt` is either a STORED block OF THIS (ACCOUNT, APP)
   (one it sent to this host itself, inside its own window), or A BLOCK
   THIS HOST KEEPS THAT THE ACCOUNT MAY READ HERE TODAY (below, "A copy
   is a pin"). Else 422 `not-stored`, with the ids that are not (at most
   64), so the client stores those and signs again. Nothing is applied.
   An id that is already LIVE for the account is not a step from the
   root before: `mismatch`.
3. every id in `release` is a LIVE block of this (account, app); else
   422 `not-live`. (An id in both lists or twice, or a list that is not
   content ids, is no order at all: 400, before anything is looked at.)
   Nothing is applied.
4. after the change the host's count equals `root.blocks`, its set value
   equals `root.set`, and the root's own block is LIVE (or the root is
   empty and nothing is live); else 422 `mismatch`. Nothing is applied.
5. the adopted become LIVE, each with the level the order's `share`
   gives it (unsaid: the owner alone), the released pins go (with their
   read level and readers' list), the root moves. The answer is the `RootAck`. The
   count and the set value are members of the `Root` it counter-signs
   (`blocks`, `set`), and the host takes a root only if they ARE its own
   count and set after the change: so the host's signature is on both,
   and it cannot say another count beside the same set. It is THE HOST'S
   WORD TO THE ACCOUNT ON WHICH SET IT
   HOLDS for that root. IT IS NOT EVIDENCE FOR A THIRD PARTY: an XOR of
   hashes is easy to collide for whoever chooses the ids, and the account
   chooses them. If a receipt is ever to lean on `set`, it must be a set
   hash that is hard to collide for the one who picks the members (each
   id hashed to a point of an elliptic curve and the points added, "ECMH",
   or a lattice hash, "LtHash"), or the root of a Merkle tree over the
   sorted ids. Not needed for freeing, and not built.

AT MOST 2,048 ids in an order, `adopt` and `release` together (74 KB;
2,048 row changes in the one transaction); one id more is refused whole
(413 `too-many`). NO CONTINUATION ORDERS: a change larger than that is
SEVERAL ROOT ORDERS, EACH A VALID ROOT ON ITS WAY.
- A folder: the root moves once for each batch of files that fits, and
  each tree on the way names exactly the files adopted so far; deleting
  a large folder moves it once for each batch released.
- ONE FILE LARGER THAN THE BOUND. An unsealed file read through its top
  block is at most 1,025 blocks and always fits. A SEALED file's parts
  are listed in the tree, whose one block bounds them: about 28,000
  parts (28 GB) for a tree holding that file alone. Such a file goes in
  several orders: the tree names the file with THE PARTS ADOPTED SO FAR
  (fewer than its size needs: the library shows it as "being uploaded",
  reads nothing of it, and goes on from there or removes it), and the
  last order completes it. Removing one goes the same way backwards.
A device that stops in the middle leaves a folder or a file partly
uploaded or partly deleted, which the person sees and which is true, and
no block that nothing names: what was stored and not yet adopted is safe
for the window, and goes after it. (Continuation orders "at the same sequence"
would need blocks adopted and not yet named, or released and still
named, for a while: the state this design exists to end.)

**What goes, and when.**

- (a) BETWEEN ROOT MOVE AND DROP THERE IS NOTHING, because there is no
  drop. A released block's pin goes in the transaction that moves the
  root. A device that dies after its order was taken leaves nothing; one
  that dies before leaves STORED blocks, which (b) takes.
- (b) A STORED BLOCK NOBODY ADOPTED BY ITS TIME IS FREED BY THE HOST.
  Storing the same block again before then sets its time anew (a slow
  upload of a large file stores its first blocks again only if it takes
  longer than the window; storing costs the account `bytes_in`, so
  holding blocks unnamed this way is paid for and gains nothing). HOW
  THE HOST DOES IT: this service has no timer; like its sessions and
  nonces it clears, at each request, a bounded number of the rows whose
  time has passed, from an index by time over ALL accounts. The account
  STOPS BEING CHARGED AT `free_at_ms`, not when the row happens to be
  cleared: the usage row is brought up to that time, not to the time of
  the request that found it. (If the node gives a local service a timer,
  the same pass runs on it; nothing else changes.)
- (c) A PIN THAT GOES TAKES THE BLOCK'S COUNT DOWN, AND AT ZERO THE FILE
  IS REMOVED AT ONCE, by the rule that stands ("A block's file and its
  pins": mark, remove the file, remove the row). The count is of pins,
  STORED or LIVE, of every account and app, plus outbox holds. So A
  BLOCK'S FILE IS FREED WHEN no account holds it live, no outbox hold
  names it, and the last store window on it has passed. ONE ACCOUNT'S
  RELEASE NEVER SHORTENS ANOTHER ACCOUNT'S WINDOW OR HOLD: a release
  takes the releaser's own pin and reads no other. Every time here is
  the host's clock, and an account's charge for a block ends at its own
  release or its own `free_at_ms`.

**What the host learns that it does not learn today.** Nothing of a new
kind. Today it sees every store, every drop with its ids, and every root
move, each with its time and its session (so each device's stores are
already told apart). What becomes EXACT where it was inferred from
timing: which stored blocks one root move took up, and which blocks that
move superseded. For a log it already sees "one block replaced by a
slightly larger one at each append"; now it is told so in the order.
Today's library holds a log's superseded blocks back until sixteen wait,
which blurs that a little; here every release rides its own move, since
a release held back in a device's memory is the leak again. The host
also learns nothing new from `blocks` and `set`: both are functions of
ids it holds. Padding and batching stay the app's.

**Two devices, and merges.** `adopt` and `release` are relative to the
root the device looked at (sequence N), computed as NAMED(new) less
NAMED(N) and the reverse. Two devices that both sign N+1: one is taken;
the other gets 409 and NOTHING of its order is applied, so its blocks
are still STORED. It reads the new root, merges, computes its lists
against N+1 and signs N+2: what it still wants it adopts, what the merge
made needless it leaves to (b). If the winner released a block the loser
also stored (the same content), the loser's adopt is answered
`not-stored` with that id and it stores it again. An order whose answer
was lost: sent again it is 409; the device reads the root, finds its own
signature there, and is done.

**A lying or buggy client.** Releases a block its root still names: its
own reads of that block fail (and its readers'); it harmed itself, as a
client that signs a root for a tree it never stored does today. Adopts a
block it never stored and may not read: refused, `not-stored`, in the
same words whether somebody else keeps it or nobody does, so the refusal
tells nothing about other accounts. Says a wrong count or set: refused,
`mismatch`.
So the host's LIVE set cannot drift away from what the roots say without
an order being refused at once; what a client cannot be kept from is
signing a tree that does not match the ids it adopted, which only it can
see and only it suffers.

**Logs.** An append stores the open segment's new block and the new
manifest and signs: adopt both, release the open segment's block before
and the manifest before. Sealing the open segment as a tail changes no
block: the next append adopts a new open block and releases only the
old manifest. A merge adopts the closed segment and the manifest and
releases the sixteen tails and the manifest before, in one order. "A
merge that stops": before the order, one STORED block, which the next
try adopts (the same id) or (b) frees; after it, nothing is left. The
room of a superseded block comes back at that append, not sixteen later.
An append is one request fewer than today's worst case (no drop) and
about 150 bytes larger. The device's memory against going back is as it
is.

**Shared blocks and read levels.** Two accounts that keep the same
unsealed block each have their own pin, state and list; one's release
does not touch the other's, and the file goes when the last pin does.
Releasing a block takes its read level and readers' list with it: that
is the owner deleting what it shared, said by its own signed order.
`POST /permission` is taken only for LIVE blocks (422 `not-live`): a
block somebody may read is one a root names. AN APP THAT SHARES A BLOCK
NAMES IT IN ITS MANIFEST (or, once there is an outbox, holds it): a block
no root names cannot be shared.

**A copy is a pin.** THE OWNER: "the client should *think* it uploaded
twice, but the server should still dedup." And, overruling a first
reading of that (under which an account could adopt only what it had
itself sent): "the issue is a client should be able to "copy" from
another user without downloading and re-uploading. For example, copying
a folder should be just a pin of the head block and a name given in
files db.. So if the user asks you to pin a CID you already have that
should count as an upload". Its bound, his too: "That is correct, you
can only pin that which you have auth to read".

So: the host keeps ONE file for a block however many accounts keep it,
and each account is counted and charged for it exactly as if it were the
only one. AN `adopt` OF AN ID THE ACCOUNT NEVER SENT SUCCEEDS, with no
bytes moved, IF THE ACCOUNT MAY READ THAT BLOCK AT THIS HOST TODAY: some
account's pin of it has the read level "anybody" or "anybody signed in",
or has this account on its list (in the same app, as the read door has
it). It then COUNTS AS THE ACCOUNT'S OWN UPLOAD: its own pin, LIVE, its
size on the account's `bytes` and under its quota (507 over it, nothing
applied), the block's count of pins one more. FOR ANY OTHER ID THE ANSWER
IS THE ONE FOR AN ID THE HOST DOES NOT KEEP: `not-stored`, from the same
lines (one function says "may read, and this size" or nothing). The
reason for the bound: whoever may fetch a block could send it again
anyway, so pinning it by its id gives them nothing new; whoever may not
must learn nothing by guessing ids. Stated limits:

- The host looks only at pins that could let somebody else read: a
  block's pins are indexed by how open they are (`Pin.open`: live and
  public or signed-in; live with a list; neither), so any number of
  holders who keep it to themselves, sorted wherever, hide nothing. It
  looks at one public or signed-in pin, and at no more than 64 pins WITH
  A LIST for one that names the asker: a block shared by list by more
  than 64 accounts, the asker on a later one's only, is answered
  `not-stored` and the client sends it. A block being removed in that
  moment likewise.
- EQUAL ANSWERS, NOT PROVABLY EQUAL TIME. An id the host keeps for
  somebody else alone and an id it does not keep get the same status,
  word, headers and length of answer, from the same function; but that
  function reads no pin row for the one and up to 64 for the other. A
  measurer of the host's answer times is not ruled out by this design.
- ONLY LIVE BLOCKS OF OTHERS CAN BE PINNED: a read level exists only on
  a live block.
- A copy sends nothing, so it costs no `bytes_in`; it is charged as
  storage from its order on.
- THE SAME APP ONLY, for a block shared by list: the read door lets a
  listed reader in only from the app the pin is in, and adoption by id
  follows it exactly (that IS "you can only pin that which you have auth
  to read"). So A COPY ACROSS APPS (a Chat attachment saved into Files)
  needs the sharing app to share the block into the other app, or the
  bytes to be fetched and stored. OPEN, NOT DESIGNED, NOT BUILT.

THE NODE'S OWNER SEES THE DEDUP: `GET /config` answers `disk { files,
bytes }` (each block once) beside `billed { blocks, bytes }` (every
account's pin in full).

- A COPY IS AN UPLOAD FOR THE ALLOWANCE TOO: an account that has used
  more than it paid and may run up is refused a block it sends, and a
  block it pins by id the same way (429 `over-allowance`, nothing
  applied). An order that only releases, or adopts what the account
  itself sent, is never refused for it.
- THE COPY'S PIN IS ITS OWN. Its read level is "the owner alone" and its
  list is empty unless the copier's own order shares it: A COPY INHERITS
  NOTHING. What the source does afterwards
  does not touch it: the source lowers its read level, or releases its
  block, and the copy is as it was; the file stays while the copy's pin
  is live. And the reverse: a copy gives its maker no way to pin the
  block again once it released it, unless it may still read somebody's.
- THE FOLDER, his example. v1: THE COPIER NAMES THE IDS. It can read the
  tree (it was shared with it: for a sealed tree it has the keys, for a
  plain one it reads the blocks), so it walks it and adopts every block's
  id, 2,048 an order, several orders for more, each a valid root of its
  own on the way; no byte of content moves, only the tree is read. Every
  one of those blocks must be readable to it at this host: the sharer
  gave the level to every block of every file ("Who may read a file"),
  so a file in several parts, a sealed file and a folder are copied
  whole; a part of a file beside them that was not shared is
  `not-stored`, and the whole order with it.
- PROPOSED, NOT BUILT: A HEAD PIN FOR PLAIN TREES. `adopt_tree: [id]` in
  the order: the host walks the links itself from one id the account may
  read and pins every block it reaches that the account may read, the
  root's `blocks` and `set` covering all of them (the client must still
  have read the tree to know them, so what is saved is the list on the
  wire, not the walk). Cost bound: the same 2,048 blocks an order, the
  walk stopping and the whole order refused (`too-many`) beyond it; each
  block the host opens to find links is read from its own disk and is
  counted to the account as a request, not as bytes out. It CANNOT EXIST
  FOR SEALED TREES: the host cannot read a sealed directory or a sealed
  file's list of parts, which is the point of sealing; there the copier,
  who has the keys, names the ids.
- THE FILES APP'S SIDE ("a name given in files db"), PROPOSED, built
  after the service: the Files plugin's `copy(source, name)`. It reads
  the source's tree (what was shared with the person), adopts its block
  ids at the person's own host in root orders that add ONE DIRECTORY
  ENTRY of the person's own, under the name given, pointing at the same
  head block; a sealed copy's keys are wrapped anew under the person's
  own folder key, as any file it adds. Where source and copy are at
  DIFFERENT hosts nothing can be pinned by id: the answer is `not-stored`
  and the library fetches and stores, as for any block the host lacks;
  the same call, slower. A copy is the person's storage from that moment
  and is shown and charged as such.

**Outbox holds** (designed, not built): a hold is its own count on the
block, beside pins. A block that is held and not LIVE is not freed by
(b); when its hold ends and no pin is left, it goes by (c). The live set
and the holds do not read each other.

**The chain's Files** has no host and no root at a host: nothing of this
applies there, and what the chain pays a deleter stays the chain's. The
Files page's idle sweep was only ever for hosts and goes.

**Blocks that are there at the change.** There is no production host.
The scratch nodes are made anew with the new rows; NO MIGRATION CODE and
no reading of rows without a state.

**What was removed** (nothing of it is kept beside the new path):

- the host: `POST /drop`, `SignedDrop`/`Drop`/`Dropped`, `DropSeen`; the
  `held` member of `GET /blocks`;
- `wire::sweep` (`candidates`, `due`); the library's `Store::sweep`,
  `Store::delete`, `Logs::sweep`, `Logs::flush`, `Files::sweep`,
  `sign_drop`, the logs' list of blocks waiting to be dropped and its
  "sixteen" rule;
- the plugin interface: `sweep_host`, `kept_blocks`, `drop_body`, and
  `my_host_domains` (its one use was the sweep; it comes back with the
  page's host locations if those need it);
- the Files page: `lib/sweep.ts`, `hooks/use-sweep.ts`, the device's
  `files.swept.<account>` note; `stores/src/sweep-due.ts`.

- THE TYPESCRIPT CLIENT OF A HOST, whole (`stores/src/host-store.ts`,
  `seam.ts`, `transfer.ts`, `device-store.ts`, `chain-store.ts`,
  `plugin-keys.ts`, `ping.ts`, the played host and every test of them, the
  walk from Node). It signed the old root update and the old drop. What
  it alone showed live is listed under "Reaching a host" as not shown
  live since the live set.

**What was added:** `RootOrder`; `blocks`, `set` and `delta` in `Root`
(`RootAck` has no new member: it signs the `Root`, and so the count and
set, as before); the pin's state and `free_at_ms`; the count and set
value for each (account, app); the refusals `not-stored`, `not-live`,
`mismatch`, `too-many`; `window_ms` in `/whoami` and the operator's
setting for it; `StoredBlock` as the answer to a store. `stored_ms`
stays in `GET /blocks` (a page shows it). The library:
`Store::move_root(root, bytes, files, adopt, release)`,
`Store::move_root_to(root, bytes, files, named)` (the repair), and
`wire::live::delta` / `live::after` (the two lists, and the count and set
after them); `Files` and `Logs` call them wherever they move a root.
`GET /blocks` answers each block's state and `free_at_ms`: an upload cut
off reads it to send only what is missing, and it is what a repair reads
(below).

**What a root NAMES** (`xfiles_client::named`), the one rule every
writer of the Files list follows: the list's own block; every part of
every file; and, for an UNSEALED file, the block of the file's own
content id (the block the read door serves it by: for a file of one part
that IS the part; for several parts the writer stores that top block and
it is named). A sealed file's content id is the id of its plain bytes,
which no host holds, and is not named. A log names its manifest's
segments, snapshot and the manifest block.

**Larger than one order.** An order carries at most 2,048 ids. The
library writes a change that is larger as several root updates, each a
valid root (a folder of many files: some files an update; replacing a
large file by a large file: the removal, then the addition). What it
cannot split it refuses (`too-many`): ONE FILE OF MORE THAN 2,048 PARTS
(2 GB) cannot be written by the library in one call. The page-side path
for such a file (parts adopted as they arrive, under a partial entry) is
NOT BUILT.

**Does the sweep have to stay for some case? No. One repair stays, and
it is not a sweep.** A client whose own idea of the named set is wrong
(a bug, a device restored from an old backup of its tables) has its
order refused `mismatch`. It then reads the host's list once and signs
the order computed against THE HOST'S LIVE SET in place of its
remembered one: adopt = NAMED(new) less LIVE, release = LIVE less
NAMED(new). That is the same order through the same door, with no timer,
no 24-hour rule and no schedule, run only after a refusal. ONLY AGAINST
THE ROOT THE CLIENT BUILT FROM: the root is read again first, and where
a second device has moved it since the refusal NOTHING IS SIGNED (the
host's live set is then that device's, and an order computed against it
would release what that device just adopted, and be taken); the client
builds again from the new root (`Store::move_root_to` answers `Stale`).
Not covered
by it, as today: an app the account stopped using, whose live set stays
and is charged until the person empties it (a root move to the empty
root that releases everything, by batches; the Files page could offer
it; not designed here).

**The tests that would prove (a), (b), (c), live, without waiting a
day.** The service reads the wall clock, and a chain test cannot move
it; so (b) is proven with the window SET SHORT, not with a moved clock:
the operator's setting (over the node's socket, as `/config` is) takes
any window, the test node sets two seconds, and `/whoami` says so.

- (a) live: an append and a merge on a real node; after each order
  `GET /blocks` lists exactly the new root's blocks, all LIVE, and the
  superseded ids are answered 404, with no second request made. A lost
  race (two sessions, same N+1): the loser's blocks are all still
  STORED and the root and the live set are the winner's. A played kill
  after the order: a second device finds nothing to clear.
- (b) live: store three blocks, adopt one, wait past the window, make
  any request: the two are gone from the list and from `/stats`, and
  the statement's `byte_ms` for them ends at their `free_at_ms` (two
  requests at different later times give the same figure). Stored again
  before the time: kept, with a later time.
- (c) live: two accounts store the same unsealed block and adopt it; one
  releases: the other still reads it; the other releases: the read door
  answers 404 at the next request and the operator's count of files is
  one less.
- chain tests (`psitest`): every refusal applies nothing (409, each 422,
  with the rows compared before and after); 2,048 ids taken and 2,049
  refused; the set value after any order of adopts and releases equals
  the XOR recomputed from the list; a permission for a STORED block is
  refused; a copy (readable: pinned with no bytes sent, charged, its own
  level; not readable: the unknown-id answer; the source's release and
  its lowered level leave the copy; the last release frees; over the
  allowance: refused; 64 private holders do not hide a public one); A
  SHARED FILE COPIED WHOLE (a file in three blocks, a sealed file, a
  folder two levels deep, pinned by their ids with no bytes sent; a part
  of an unshared file beside them `not-stored`; a new part adopted with
  its level pinned at once, no permission order between; a level for an
  id not adopted 400); TWO ORDERS FOR THE ONE NEXT ROOT (the first
  taken, the second 409 and nothing of it applied; a service takes
  requests one after another, so that is what "at once" is here); the
  window (charged to `free_at_ms` exactly, one account's time never
  another's); a file whose removal the node stopped before is freed at a
  later request. BUILT, 9 tests.
- library tests against the played host: the lists from two named sets;
  the repair after a `mismatch`; a folder larger than one order goes in
  whole moves.

**Ruled (the coordinator, 2026-12-13; the supervisor's builder read the
text and added the points on the count that frees, the bound, and the
signed count; the owner ruled adoption by id, "A copy is a pin"):** the window is the host's published
setting with a floor of one hour, as above; storing again resets the
time; a read level only for LIVE blocks, so AN APP THAT SHARES A BLOCK
NAMES IT IN ITS MANIFEST OR HOLDS IT (written into "What an app calls",
3A); the XOR set value stays, with what it is not; no timer (asked of
the node side: may a node-local service be run on a timer; not a
blocker); the wire version moves and nothing signed before is carried
over; the test-only TypeScript client is removed with this change (no
TypeScript signer of root orders) and its seven live cases become the
Rust walks' to show; more root moves for large changes are
accepted; and an app the account stopped using keeps its live set and
its charge until the person empties it, which the Files page will say
where it later offers "empty this app's storage" (its words, for then:
"<app> still keeps <size> at <host>, and you are charged for it. Empty
it: everything <app> stored there is removed. This cannot be undone.").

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
- THE MODEL RESTATED, which overrides what went before where they
  differ: "assumption: everyone attempts to have pubkey asociated with
  blockchain... everyone attempts direct connect... on fallback...
  everyone can have one or more hosts published on blockchain... these
  hosts hold their inbox and outbox... and the chain itself hosts an
  inbox and outbox for every user. The sender picks where they will pin
  the ipfs data, then can put the notice on the inbox... in fact, it
  takes a single outbox IPFS link on chain and the user can publish all
  of their outgoing messages... the inbox takes 1 slot per sender small
  fee for on chain so not an issue. So I would say use their provider if
  they give you a free inbox slot, else post to chain for a paid inbox
  slot."
- ONE ENTRY FOR AN ACCOUNT, NOT FOR AN APP: "no, one entry per account,
  not per account/app... whoever is coordinating the account organizes
  all apps under one IPFS root. so this should be a feature coordinated
  by Home as part of message passing. Home fetches the IPFS root, then
  takes the folder for the app in question and returns just the sub
  folder."

THE ORDER OF THINGS, as he gave it:

1. EVERYBODY HAS A KEY ON THE CHAIN (the account's `Account` row, made
   with the account). Whoever has none cannot be sealed to, and nothing
   is sent (`no-keys`).
2. EVERYBODY TRIES A DIRECT CONNECTION FIRST (3). Two people online with
   a live channel put nothing at a host and nothing on chain.
3. THE FALLBACK IS AN INBOX AND AN OUTBOX. An account may publish ONE OR
   MORE HOSTS on the chain; they hold its inbox and its outbox. AND THE
   CHAIN ITSELF HAS AN INBOX AND AN OUTBOX FOR EVERY ACCOUNT, always,
   whatever hosts it has.
4. THE SENDER PICKS WHERE IT PINS what it sends (one of its hosts; or,
   with no host, the chain's own Files), and then puts A NOTICE in the
   receiver's inbox. THE SENDER'S RULE FOR WHICH INBOX, his words: "use
   their provider if they give you a free inbox slot, else post to chain
   for a paid inbox slot".

So there are three things: A NOTICE in an inbox of the receiver's (one
small entry, one for each sender, that says "this account has something
for you, here"), ONE FOLDER for that receiver in the sender's outbox (a
sub-folder for each app, under one root), and A FETCH by the receiver.
The chain never carries a message's content unless the sender chose to
pin in the chain's Files.

WITHDRAWN BY THAT RESTATEMENT, so that nobody reads an older commit as
current: "one inbox host for an account" and `setInbox`; hiding the
inbox host and `no-inbox`; "nothing ever falls to the chain" and "a full
inbox never leads to the chain"; "the chain is a host only for an
account that named it"; message bodies as rows of a mailbox service.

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

**One or more hosts, published, and the chain beside them.** An account's
hosts are its list in the registry, in its order, AND THE LIST IS
PUBLISHED: any signed-in account reads it, as it reads the account's
key. (So the worry that a post could be used to test "does X use host
H" is gone: it is not a secret. What stays told only to the account and
the host named: deposits and what was drawn.) EVERY HOST OF THE LIST
TAKES NOTICES FOR THE ACCOUNT; a host not on the list answers a post for
it as for an account it has never heard of. A SENDER TRIES THEM IN THE
ACCOUNT'S OWN ORDER and takes the first free slot (5); the receiver's
coordinator looks at each of them, and at the chain's inbox, which every
account has. An account pins its outbox at whichever of its own hosts it
picks (the first, unless the person says otherwise), and its offers say
where in `at`.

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
            at: String,               // WHERE THE SENDER PINNED: the domain of one of its hosts (at most 64 bytes), or the word `chain` (the chain's Files)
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

**HOW AN OFFER, A CLEAR, AN INBOX RULE AND AN OUTBOX PERMISSION ARE
AUTHENTICATED IS PENDING THE OWNER.** The two ways are laid out in the
key design (`APP-KEYS-DESIGN.md` on `claude/app-keys` at e4e68c8976,
"6D. The coordinator's label"; read, not copied): (a) KEY AGREEMENT, with
no signature anywhere; (b) THE ACCOUNT'S STATEMENT KEY. THIS TEXT DOES
NOT SETTLE IT. Wherever it says "signed", "signature", `SignedOffer` or
"signed order" of these, read "carrying the proof of whichever way is
chosen". What follows is 6D's, said here so the two texts agree.

FIXED EITHER WAY:

- NO CHILD OF THE FIRST-CONTACT KEY EVER SIGNS. The encryption root
  opens boxes (and, in (a), agrees); it never signs.
- THE LABEL'S KEYS are three public children of the account's
  first-contact key at paths of their own, which anybody computes from
  the `Account` row: `seal` (the top block is sealed to it), and, used
  in (a) only, `pair` (two accounts' coordinators agree under it) and
  `host` (an account's coordinator and a host agree under it). NOTHING
  NEW IS PUBLISHED for them. So the question this text raised earlier,
  "a label has no number: what does a verifier check against?", is
  answered there.
- ONE OPERATION SET IN THE VAULT (`coord/*`: keys, top-open, session,
  offer, offer-check, clear, inbox-rule, permit), with no app, label,
  path, context or digest among its arguments; the vault builds the
  frame and knows each record's type. Never reached through the broker.
- THE CHAIN FORM (7) RESTS ON THE TRANSACTION'S SENDER AND ON NOTHING
  ELSE: a row is `from`'s because `from` sent the transaction. No proof
  of either way is checked by a chain service (under (a) it could check
  none), so 7 is the same whichever is chosen.

UNDER (b) everything else below stands as written: the host, the
receiver's coordinator and anybody else can verify each order from the
account's row. It needs the `statement` member in the `Account` row.

UNDER (a), what changes, and this text is to be read so:

- A POSTED OFFER CARRIES TWO PROOFS: one under (sender, host), which the
  receiver's HOST checks with its own key, so it knows WHO POSTED and its
  caps for a sender hold; and one under (sender, receiver), which the
  host CANNOT check and keeps beside the offer for the receiver. A
  session is opened the same way (agreement between the account's
  `host` key and the host's published key, over the host's nonce), so it
  cannot be played to another host.
- A HOST CANNOT FORGE AN OFFER (it has neither account's private half).
  It can store junk, withhold, or hand back an older true one; the
  receiver's own check (the proof, `to`, the expiry, the sequence above
  what it handled, 1) and the ack cover those, as with signatures. THE
  OFFER HANDED BACK WITH A 409 must be checked by the SENDER before it
  goes on from that count.
- A HOST CAN FORGE, AT ITSELF, a clear, an inbox rule, a permission and a
  session: it makes every proof that only it checks. It gains nothing it
  could not do by misbehaving (drop an entry, refuse a sender, answer
  "full"). WHAT IS LOST IS EVIDENCE: an account cannot show it never
  ordered what the host did, and a host cannot show it was ordered. In
  particular "the payer signs for the exception" (4) becomes the host's
  word: a host could claim a permission that makes the pinner pay for a
  guest. A host bills on its own signed statement already; under (a)
  the orders behind it cannot be shown.
- THE REPLY PROOF IN 5 IS LOST in the form written there (a host cannot
  check the receiver's offer to the sender). Its other form: the
  receiver's coordinator names to ITS OWN host, by an order that host
  checks, the accounts it has written to; a post from one of those is
  not counted against the 50 a day.
- A leaked `pair` private key of an account lets its holder make offers
  "from anybody" that THAT account accepts (not others). A terminal
  handed the decryption master IS then the coordinator in full.
- Deniability is gained: nothing a coordinator sent proves to an
  outsider that it sent it.
- ASKED OF THIS WORK under (a): at each host AN AGREEMENT KEY that is not
  the key the host signs with (a second key in the `hosts` row, or a
  public child of an extended one), and an operation in the node's vault
  that checks a proof (`check(their key, record, proof) -> bool`) and
  never answers the agreed secret. Not designed further until chosen.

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
  outbox items), proved by the vault's coordinator operations and by
  nothing else (how: pending, above). A verifier takes the label from
  nothing in the message. One path, whichever way is chosen;
- the account's SPACE, at the host it pins at, for what the coordinator keeps
  (its manifest, the outbox, what it fetched): counted and charged to
  the account in one place;
- THE TOP BLOCK'S SEAL: to the receiver's `seal` key under the label
  (2). The vault's `coord/top-open` opens ONLY a block sealed to that
  key: it is not a general opening the dock could point at an app's
  block.

**The paths that can produce a signature or a key under the label,
listed, and where each is closed.** As far as a host can tell, whoever
holds the account's key under the label IS the coordinator. So:

| Path | Today | What is asked |
|---|---|---|
| A plugin's call through the broker (`app_pub`, `app_decap`, the signing call): the app is the broker's stamp, never an argument | the stamp is the asking module's account name, so it cannot be the label. AND THE VAULT NOW REFUSES ANY APP THAT IS NOT AN ACCOUNT'S NAME in every operation that takes one, before it is opened (built on `claude/app-keys`, 100d39160a, by the key design's account: I have not run it) | that it holds a CLOSED LIST of the `psibase/` labels it knows, not a test of the prefix |
| THE VAULT'S COORDINATOR OPERATIONS (`coord/*`, the key design's 6D): keys, top-open, session, offer, offer-check, clear, inbox-rule, permit | designed there, not built | ONE SET, WITH THE LABEL FIXED INSIDE THE VAULT AND NEVER AN ARGUMENT, reachable ONLY on the dock's top page's own channel, never through the broker. Each takes a record of a type the vault knows and frames; none takes a digest. The limit 6D states: it is Supervisor's frame that holds the gate, as it holds every app's stamp today |
| The terminal: clpsi's vault process | is handed roots at login and derives for the app its broker stamps | the same operation set in clpsi's vault process, for the terminal itself and for no app run in it. What 6D says of the hand-off: under (a) a terminal handed the decryption master can act as the coordinator with nothing else handed (a named switch, not a wall); under (b) the statement key is a third item with a wall |
| x-files, at a host | READ IN THE CODE: a session's app must parse as an account name (`account_of`; else 400 "not an account and an app"), and then ANY such name is taken: `app_sig_key` derives the key for whatever number is named; nothing checks that the app exists or who asks | x-files takes a session whose app is not an account name ONLY where the whole string is exactly `psibase/coordinator`, checks it against the label's key, and lets the inbox and outbox doors be used by that session alone. EVERY OTHER DOOR of x-files (blocks, roots, permissions of an app's space) REFUSES a session under the label except for the coordinator's own space |
| The published key a verifier checks against | an account publishes roots from which a host derives an APP's key by the app's number | answered by 6D: three public children of the first-contact key (`seal`, `pair`, `host`), computed from the `Account` row, nothing new published; under (b) the row's `statement` member instead of `pair` and `host` |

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

| Door at EACH HOST OF THE RECEIVER'S LIST | Who | What |
|---|---|---|
| `POST /v1/inbox/<to>` | a session of the SENDER under the coordinator's label | `SignedOffer` → 200. Taken where: this host is on `to`'s published list; the offer's proof is the sender's coordinator's and `from` is the session's account; `at` is `chain` or the domain of a host on `from`'s published list (the host reads the registry's rows on chain); `time_ms` is within five minutes of the host's clock and `expires_ms` at most ninety days after it; and `sequence` is GREATER than that of the entry it holds from this sender, which it then REPLACES. Not greater: 409, AND THE ANSWER CARRIES THE `SignedOffer` THE HOST HOLDS, so a sender that lost its count reads its own last offer back and goes on from there. |
| `GET /v1/inbox[?after=<from>]` | a session of the RECEIVER under the coordinator's label | → `Offers { offers: [SignedOffer], more }`, 200 at a time, in the order of the senders' names. Its own inbox and nobody else's. Counted as the receiver's own read (bytes out, a request), like any read of its own. |
| `POST /v1/inbox/clear` | the RECEIVER's signed order (`Clear { to, host, domain, entries: [(from, sequence)], time_ms }`, at most 200 entries, one signature) | → `Cleared { entries }`. AN ENTRY GOES ONLY IF ITS SEQUENCE IS THE ONE NAMED: an offer that arrived meanwhile has a greater one and stays. Taken once and never after a later one, as a drop is (the host keeps the `time_ms` of the last clear taken for the account). |
| `POST /v1/inbox/rule` | the RECEIVER's signed order (`InboxRule { to, host, domain, refuse: [account], only: [account], only_these: bool, time_ms }`, each list at most 256) | Replaces the account's rule here (5). Taken only if later than the last; where the host holds NO rule for the account (it lost it), one of any time. `GET /v1/inbox/rule`: its own, to a session of the receiver. |

So "several messages are just an update": anything new in any app is a new
top block and the next sequence, replacing the entry. AN ACK NEVER EMPTIES
AN ENTRY: `root` and `bytes` always say the folder as it is, so an offer
that only raises `acked` carries the same root as the one before and
loses nothing the receiver has not fetched yet. No ack is sent for an
offer that only raised `acked`. An ack alone is not put on chain where
a host of the sender's gives a free slot; where none does, it travels
as mail does on that path (7): in a sealed top block under the
receiver's own link, never as a number on chain.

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
handled, THE ROOT of that offer (so that an offer which only raised
`acked` is told from one that brought something), and the latest
`expires_ms` among the offers it has SEEN from that sender, those it
cleared unfetched too; and it clears unfetched any offer not above that
sequence. WHERE: in the
coordinator's own store at the receiver's host (the account's space
under the coordinator's label), so every device of the account has it and a new device does not
fetch everything again. WHEN A ROW GOES: when that latest expiry has
passed; any offer it guarded against is refused as expired from then on.

THE SENDER'S SIDE OF A LOST ENTRY (a host that lost its `mail` state, see
"Where it is stored"): when it opens, the sender's coordinator POSTS
AGAIN EVERY OFFER NOT YET ACKED, WITH THE SAME SEQUENCE and a new
`time_ms`. 409: the host still holds it (or a later one), nothing to do.
200: it had been lost and is back. The receiver's guard above takes the
same sequence twice as one. SO THAT THIS DOES NOT EAT THE CAPS (5): a
post answered 409 for the same sequence is NOT COUNTED by the host; the
coordinator posts again at most ONCE A DAY for a receiver. ON CHAIN
nothing is posted again FOR THIS REASON (a row there is not lost by a
power failure); a slot there goes by the receiver's own `clear` or by
its expiry, and the sender looks for exactly that (7).

An entry past `expires_ms` is removed by the host: a few of the oldest
with each post anywhere, and, where a post finds an inbox full, THAT
inbox's expired entries first, before it answers.

### 2. The outbox: one folder for a receiver, a sub-folder for each app

AN OUTBOX ITEM is a file the sender keeps where it pins (here: at one of
its own hosts; the chain's Files is in 7), in the
account's space under the coordinator's label, with GUESTS named on it. For each receiver
the sender's coordinator keeps ONE FOLDER:

- THE TOP BLOCK, sealed to the receiver's ACCOUNT-LEVEL key (below),
  FILLED UP before it is sealed to the same ladder as on chain (7), so
  that its size does not count the apps and files for a host: a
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
- ONE TOP BLOCK FOR A SEQUENCE. A top block is sealed, so two devices
  writing it from one state would make two content ids for one sequence,
  and one would stay in the outbox, offered to nobody and charged. So
  the device that sealed the top block PUTS ITS CONTENT ID IN THE
  MANIFEST (a second root move) BEFORE IT POSTS; a device that finds one
  there for that sequence posts that one and seals none.
- EVERY `put` IS IN THE MANIFEST WITH ITS TIME, and every drop the
  coordinator signs takes ONLY what the MERGED manifest does not name:
  so one device never drops a file another has just `put` for an offer
  on its way. A `put` that no offer has named after 24 HOURS is dropped
  (3A says so to apps).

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
stands. (A hold is its own count on the block, beside the live set: "The live
set", "Outbox holds". No host has one yet: there is no outbox.) That is what lets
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
  NOT SAY THE BYTES ARRIVED, still less that the guest kept them. A bit
  is set whoever paid for the read, the guest included. The bits are at
  the store's default durability, so after a host's power loss an item
  may wait for a guest who will not come again: `delete_fetched` IS
  TAKEN ONLY WITH AN `expires_ms` THAT IS NOT ZERO.
- A GUEST ASKS FOR A PART WHOLE. With K × parts requests paid by the
  pinner, a coordinator that read in small ranges would use them up
  before it had the file and be refused "without payment". So the
  coordinator's fetch is one request a part (a cut one asked again from
  where it stopped: that is what K = 2 is for).
- THE COUNT AND THE CHARGE ARE IN TWO STORES (the count under `mail`,
  the month's usage in x-files' own rows) and do not commit together. A
  stop between them is ACCEPTED EITHER WAY: a read counted and not
  charged, or charged and not counted, once.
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
request, the receiver's own, counted like any read of its own: 2,880
requests a day for a page open all day, a small part of a cent at the
prices in "Trying it"; and after ten looks that found nothing Home
looks every 2 minutes until something comes or the person acts). A
sender who is online and may reach the
receiver through the dock's peer channel says "look now", and Home looks
at once. An app is told by `onChanged` (3A) and never looks itself. At a look Home lists the inbox at EACH HOST OF THE ACCOUNT'S LIST and
its slots in the chain's inbox (7); where one sender has entries in more
than one of them it takes the one with the greatest sequence and clears
the others; and for each offer checks: the signature against the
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
coordinator opens; then the sub-folder blocks and files it lists, AS THEY
ARE (sealed; the coordinator opens none of them), into the coordinator's
own store at the receiver's host, KEPT BY (SENDER, APP): a block is the
app's to read only because it was FETCHED FROM THAT SENDER UNDER THAT
APP'S LINE. It is never "found" by its content id among what the account
already holds: a sender whose top block names, under app A's line, a
block the receiver has from somebody else (or of its own) gets it
fetched from the SENDER'S outbox or not at all, so nobody learns "this
account holds block X" by naming it, and app A is never served a block
of another line.

A TOP BLOCK IS REFUSED WHOLE where a line's app is not an account's
name, where two lines name one app, or where its sizes add up to more
than the offer's `bytes`; a file longer than the top block says is cut
off and refused.

**What the receiver will hold, and what happens above it.** The receiver
pays for its own copy, so it is the receiver's figures that bound it.
All are settings of the person's, kept by Home; the defaults are
proposals:

| Figure | Default | What it bounds |
|---|---|---|
| Held unread for ONE SENDER who is a contact, in all | 100 MB | everything of that sender's in the coordinator's store that no app has said `done` for |
| Held unread for ONE SENDER who is not a contact, in all | 10 MB | the same. "In all, while held": not "an offer", so a stranger cannot send a new 10 MB with every update |
| Held for ALL non-contacts together | 100 MB | the sum of the line above over every stranger |
| A held copy for an app the person does not have | kept until the offer's `expires_ms`, then dropped | so nothing is held for ever for an app never opened |

OVER A FIGURE, OR WITH THE RECEIVER'S STORE FULL, NOTHING IS COPIED AND
THE ENTRY STAYS: uncleared at the inbox and unacked. The sender's outbox
is then the store, which the sender is already paying for, and the
sender sees "not yet received". Home says which it is ("<sender> has
sent 240 MB, more than you keep unread for one person. Fetch it?"; or
"Your storage at <host> is full: mail is waiting at the senders"). Above
a figure the person may fetch by saying so, for that once.

A FULL STORE MUST NOT STOP MAIL FROM OTHERS. Mail is fetched SENDER BY
SENDER, contacts first, and each sender's root stands alone: one that
does not fit is left at its sender and the next is tried. When room is
short, STRANGERS' HELD COPIES ARE DROPPED FIRST (those for apps the
person does not have, oldest first; their entries were never acked for
those lines, below, so the senders still hold them), and Home says so.
Clearing an entry and raising an ack need no room, so a full store
never freezes the inbox.

THE CLEAR AND THE ACK, AND WHEN. For each line of the root the
coordinator has one of two things to say: TAKEN (everything of the line
is in its store) or NOT TAKEN (refused over a figure, dropped by the
person, a line from a stranger for an app the person does not have).
THE ACK IS A LINE'S, NOT ONLY A ROOT'S (8). And it is raised ONLY AFTER
THE STORE'S WRITE IS DURABLE: after the ack the sender deletes, so this
is the one write here that cannot be asked for again. That needs one
thing of the host, asked for and not built: a store of a block may ask
to be answered only when the block and its row have reached the disk
(`durable`); the coordinator stores fetched mail that way and acks on
that answer. Then the entry is cleared. So an entry is cleared for all
of the account's devices only once what it named is where all of them
read it, and nothing waits on an app being open.

HANDING AN APP ITS SUB-FOLDER: the coordinator keeps, for each (sender,
app), the content ids of the sub-folder blocks the app last said `done`
for, IN ITS OWN STORE, where every device of the account reads it (not
in a device: each device that asks is handed a sub-folder until one
says `done`, 3A). Where the top block's line for the app names another, it tells the app
"your sub-folder from <sender> changed" (3A), and the app reads its
sub-folder blocks and their files, and nothing else, from the
coordinator.

AN APP THAT IS NOT INSTALLED, OR NOT APPROVED, ON THE RECEIVER'S SIDE.
FROM A CONTACT: the coordinator holds the line unread (within the
figures above, until the offer's expiry) and Home shows "<sender> sent
you something in <app>", the app's name as text and never a link the
sender supplied. It is handed over when the person opens the app and
approves it, or dropped when the person says so. FROM AN ACCOUNT THAT IS
NOT A CONTACT: the line is NOT TAKEN and NOTHING IS SHOWN (a stranger
does not get to advertise an app in the person's Home); the sender's app
is told `declined` (3A).

A GUEST REFUSED BY THE SENDER'S HOST for having nothing there (past what
the pinner pays, 4): the entry stays, and Home says so in words ("mail
from <sender> is waiting at <host>, which will not send it again without
payment"), rather than nothing.

HOW THE RECEIVER FINDS WHAT WAS SENT: THE NOTICE SAYS WHERE IT IS PINNED
(`at`: a host of the sender's published list, or `chain`). A notice in
a host's inbox also carries the folder's root. A notice in the chain's
inbox carries neither: it says "look at my outbox link", and the
receiver finds its folder under the sender's one link on chain (7).

HOW THE SENDER FINDS THE RECEIVER'S INBOX: THE REGISTRY PUBLISHES THE
RECEIVER'S HOSTS (`hostsOf`, to any signed-in account), and the chain's
inbox needs no finding. THE SENDER'S RULE, in order:

1. the receiver's hosts, in the receiver's order, AT MOST THE FIRST TWO:
   the first that takes the notice (200) is used. THAT IS "A FREE INBOX
   SLOT": the host took it within its caps (5), and nobody is charged
   for it;
2. NO HOST GAVE ONE (the receiver lists none; each tried answered
   "full", which is also what a refusal and a cap look like; none could
   be verified as the registry's; the person has not allowed that host
   (below); or TEN SECONDS IN ALL have passed, however many were tried):
   THE CHAIN'S INBOX, A PAID SLOT (7): one slot for the pair, paid by
   the sender.

No sender is left with nowhere to put a notice, and a send waits at most
ten seconds for hosts: the chain's slot is always there. Home says after
the fact where a notice went ("sent through <host>", or "sent through
the network").

THE POST GOES BY THE ONE PATH, LIKE EVERY REQUEST TO A HOST. The host is
one the RECEIVER chose, and a post tells it the sender's network
address, account, the moment, `bytes`, where the sender pins and the
root (6). Anybody a person writes to could list hosts it runs, answering
"full" for ever, to collect that at every send. So A HOST THAT IS NOT ON
THE PERSON'S OWN LIST AND THAT THE PERSON HAS NOT ALLOWED IS NOT REACHED
UNASKED, whoever the receiver is, a contact included: Home asks once FOR
THAT HOST (3A), and until the person has answered, or where they said
no, that host is skipped and the rule goes on to the next or to the
chain. A receiver that changes its list later is asked about again only
for a host that is new to the person.

THE RECEIVER'S REFUSE LIST IS APPLIED BY THE RECEIVER'S COORDINATOR WHEN
IT READS, FOR A HOST'S INBOX AND THE CHAIN'S ALIKE: a refused sender's
notice, wherever it lies, is never fetched. So a refused sender who is
told "full" by the host and pays for the chain's slot HAS GAINED
NOTHING.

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

TAKING A HOST OFF THE LIST MUST NOT STRAND ENTRIES. The receiver's side:
before a host is taken off the coordinator drains its inbox there
(fetch, store, clear); and THAT HOST GOES ON ANSWERING THE RECEIVER'S
`GET /v1/inbox` AND CLEAR FOR 30 DAYS after it left the list, taking no
new post in that time (it answers senders as for an
unknown account, and they look the host up again), then drops what is
left. The sender's side: every waiting item and its permission is at the
new host before the first offer naming the new `at` is posted; the
offers still out name the old host, which keeps serving their guests
until the sender clears there. THE COORDINATOR'S OWN STORE MOVES WITH
THE HOST IT IS PINNED AT: its manifest, the guard rows, the held lines and what
apps have not said `done` for are copied to the new host (the library's
ordinary move of a space, host to host) BEFORE the registry is changed;
a change is refused by Home while that copy is not whole.

### 3A. What an app calls (the dock's message passing; PROPOSED shape)

In the style of the dock's calls for hosts outside the network: a page's
library asks the dock, the dock answers by the page's own number for the
request, and what the dock does it does as the account, never as the
app. In common-lib, `dock.pass`.

**Which app asks: defined for each path, never an argument.**

- A PAGE: the app of THE DOCK'S OWN DIRECT CHILD FRAME that the message
  came from. A message from any other window (a frame inside an app's
  frame, a pop-up, another tab) is refused.
- A PLUGIN: the plugin THAT MADE THE CALL, as the broker stamped it. If
  app A's plugin calls app B's plugin and B's calls `pass`, the asker is
  B: A gets only what B's plugin chooses to offer it, and B's mail never
  lands in A's line.
- A TERMINAL: the app whose plugin or view clpsi's broker stamped for
  the call; clpsi answers as the dock does.
- THIS PATH CARRIES AN APP'S ASK TO THE COORDINATOR AND NEVER A VAULT
  OPERATION UNDER THE LABEL. It is the one place where a plugin's path
  and the coordinator meet: what crosses it is the calls below and
  nothing else, and the coordinator decides what it then does as itself.

    // SENDING
    put(to: string[], bytes) -> cid
        // "Keep this sealed file in my line for these accounts." At most 1 MiB a call (a larger file is
        // its parts, as everywhere); `to` at most 64. Nothing is offered yet. A `put` THAT NO `offer` HAS
        // NAMED AFTER 24 HOURS IS DROPPED. Where the person has no host and pins in the chain's Files (7):
        // at most 64 KiB (a setting), else `too-large`.
    limits() -> { fileBytes, guests, pinsOnChain }
        // WHAT A `put` MAY BE NOW for this account, asked BEFORE a send: `fileBytes` 1 MiB where the person
        // pins at a host, 64 KiB (their setting) where they pin in the chain's Files; `guests` 64;
        // `pinsOnChain`: the person has no host. So an app can say "this is delivered when @x is online"
        // before the person sends, not after a `too-large`; and an app knows when what it pins is on a chain.
    mine(to: string) -> [{ folder: cid, files: cid[] }]
        // What the app's line for `to` holds now. More than one only after two devices offered at once.
    offer(to: string, folder: bytes, files: cid[], replaces: cid[], options?: { expiresDays?, deleteFetched? }) -> { handle: cid }
        // "Add this sealed sub-folder block for `to`, with these files under it, in the place of the blocks
        // named in `replaces`." The coordinator stores the block, moves its own root (merging, 2), writes the
        // top block, has the permissions and the offer proved, posts it (after its 2 seconds of gathering).
        // An empty `folder`: only take `replaces` out.
        // CHECKED, each or the call is refused: every one of `files` is a `put` OF THIS APP FOR THIS `to`,
        // still held; every one of `replaces` is a sub-folder block OF THIS APP'S LINE for this `to`.
        // THE HANDLE IS THE APP'S OWN: the content id of the sub-folder block it just gave. Never the pair's
        // sequence, which counts every app's updates between the two accounts.
        // Answers: the handle; or a word and nothing sent: `asked` (the person is being asked, below; `onSent`
        // will say), `refused` (the person said no), `no-keys`, `files-full`, `over-budget`
        // (also where the notice would need the chain's paid slot and the app's budget does not cover the
        // fee), `too-large`. There is no "held": a notice always has somewhere to go (3).
    onSent(listener: ({ to, handle, state }) => void) -> stop()
        // Named and stopped as the dock's other listeners are (`dock.peer.onMessage`): the call returns the
        // function that stops it.
        // `state`: "posted"; "received": DURABLE AT THE RECEIVER. The sub-folder and its files are in the
        // receiver's coordinator's store AT A HOST OF THEIRS (or, for a receiver with no host, in the chain's
        // Files), written durably (3), or the receiver's app said `done`. NEVER "in the memory of a device
        // that fetched": it must survive the loss of that device, because it is what lets the sender offer
        // a line without those files; "declined" (the receiver did not take this line: the app
        // may delete or try again later; it is NOT lost by anybody's mistake); "never-fetched" (expired);
        // "refused" (the person said no to this receiver).

    // RECEIVING
    waiting() -> [{ from, accepted: "contact" | "just-now", folders: [{ folder: cid, files: [{ cid, size }] }] }]
        // The app's own sub-folders that changed since it last said `done` (several from one sender only
        // after two of the sender's devices offered at once). THE SAME ANSWER ON EVERY DEVICE OF THE
        // RECEIVER UNTIL `done`: what was handed and what is done is kept in the coordinator's store, which
        // every device of the account reads, not in a device. A sub-folder is handed to the app on each
        // device that asks until one of them says `done`; after that the other devices learn it only from
        // the app's own store. `read` likewise.
    onChanged(listener: ({ from, folders }) => void) -> stop()
        // "Your sub-folder from `from` changed." For an OPEN page. A CLOSED APP: where the person let the
        // app reach them while closed (the dock's grant "May reach you when closed", read through the
        // dock's list as every grant is), Home holds the change and loads the app's page behind, as it does
        // for a blob the introducer held: the same grant and the same hold, nothing new. Without the grant
        // `waiting()` says it at the app's next opening. (Home itself must be open: nothing wakes Home, 3.)
    read(from: string, cid, range?) -> bytes
        // A sub-folder block of THIS APP'S LINE FROM `from`, or one of the files it lists, AS FETCHED FROM
        // THAT SENDER UNDER THAT LINE (3). Any other content id is refused, whoever's it is and wherever
        // else the account may hold it.
    done(from: string, folder: cid)
        // "I have what I need of that sub-folder in my own store." The coordinator may drop its copy.

AN APP'S DUTY THE COORDINATOR CANNOT CHECK: `replaces` takes the app's
own blocks out, and the blocks are sealed to the receiver, so the app
folds two of them into one only from ITS OWN state. THE RULE FOR AN APP
WITH SEVERAL DEVICES: A DEVICE NAMES IN `replaces` ONLY A BLOCK IT MADE
ITSELF, OR ONE WHOSE EVERY FILE `onSent` HAS SAID IS "received". With
it two devices never lose each other's line, and the blocks of a device
that is gone go when their files are received or at their expiry. An
app that names in `replaces` a block of its other device that the
receiver has not fetched loses its own message. It cannot touch another
app's line.

FROM CHAT'S READING (its DESIGN.md, "One API", at 9d742d4128: Chat
withdrew its own `dock.mail` and takes `dock.pass` with seven changes).
SIX ARE TAKEN ABOVE: the listeners' names and their stop functions;
`limits()`; "received" means durable at the receiver; `waiting()` and
`read` the same on every device until `done`; a closed app under the
reach grant; the `replaces` rule. ONE IS NOT TAKEN AS ASKED, because it
undoes things this text was reviewed for: "THE SUB-FOLDER BLOCK IS THE
APP'S BYTES, SEALED OR NOT AS THE APP CHOOSES" (Chat would send a plain
list of message id and content id, to spare one vault question for each
of up to 31 members). The coordinator cannot tell a sealed block from a
plain one and does not try, so nothing stops an app. But a plain
sub-folder block is read by more than the sender's host:
- BY HOME, on both sides: "the coordinator cannot read an app's mail,
  checked against every step" (1) would no longer hold for that app;
- BY THE SENDER'S HOST, which then knows WHICH APP it is from the
  block's shape and reads its list: 6 says nobody but the two accounts
  learns in which apps, and the top block is padded so that hosts
  cannot even count them;
- ON THE CHAIN'S FILES PATH (a sender with no host, 7), where the
  blocks are at the read level "signed-in accounts" and stay in the
  chain's history: by any signed-in account that learns the content id
  and by whoever runs a node, for good. 7 says "all but the directory
  sealed".
The content ids of the files are in the permission's list either way,
as Chat says; the message ids, the app and the grouping are not. WHAT
IS DECIDED (2026-12-13): THE SUB-FOLDER BLOCK IS ALWAYS SEALED, on
every path. An app MAY SEAL IT ONCE, under a key it already shares with
the receivers (for Chat, the conversation's), so there is no vault
question for each member; the block is then still sealed bytes to
everybody else: Home, the hosts, and the chain's Files path.

**Before the first send to somebody new, Home asks the person. Once.**
The first time an app offers to an account that is NEITHER A CONTACT NOR
ONE THAT APP HAS BEEN HANDED MAIL FROM, Home asks, and `offer` answers
`asked` meanwhile:

    "<app> wants to send to <account>. It will be kept at <where you pin>
     until <account> has it."
     [Send]  [Not this time]  [Never to <account> from <app>]

- It is asked ONCE for each (app, receiver). For a live app this is the
  same moment as its own "start a conversation with <account>": ONE
  QUESTION, AND IT IS HOME'S; the app shows none of its own.
- TWO OTHER THINGS ARE ASKED BY HOME, EACH ONCE, FOR A CONTACT AS FOR A
  STRANGER, and where they fall at the same moment as the question
  above they are lines of THAT dialog, not dialogs of their own:
  1. A HOST THE RECEIVER CHOSE, NEW TO THE PERSON (3): "To tell
     <account>, Home would contact <host's name> (<domain>), a host
     <account> chose. It will see your network address and that you
     wrote. [Allow <host>] [Not this host]". Once for a host, kept with
     the person's allowed hosts; "not this host" sends that notice by
     the next host or the network.
  2. THE NETWORK ITSELF, THE FIRST TIME A NOTICE OF THIS ACCOUNT WOULD
     GO ON CHAIN (7): "<account>'s hosts have no room, so this would be
     sent through the network itself. That costs about <cost> each time
     a new person is written to this way, and the network then records
     for good that you wrote to them: now, that you wrote to <account>.
     [Send this way, and do not ask again] [Not this time]". ONCE: the
     answer is the person's setting "send through the network without
     asking, within my budget" (3A's budget, below), which they can turn
     off; with it on, each later one is said after the fact with the
     pair it recorded ("sent through the network: it is on record that
     you wrote to <account>"). Declined: nothing is sent and the app is
     told `refused`.
- WHY IT MUST BE ASKED: without it one approved app could offer to fifty
  strangers in the person's name, use up the account's sending
  allowance for the day, carry out whatever it holds to any account,
  and test any account name for "has keys" or "has an inbox".
- `no-keys` is answered only AFTER the person said "Send": an app
  learns nothing about an account the person did not agree to write to.

What an app CANNOT do through these: name another app; learn that another
app has anything waiting; see the top block, the offer, the sender's
host or the sequence of the pair; be served a block of another line;
reach a host; send to somebody new without the person. What the
coordinator cannot do: open a sub-folder or a file.

FUEL AND APPROVAL (issue #2531 of the psibase repository, by number; not
read here, so what "approval" covers and an app's default budget are
taken from it when this is built and are NOT DETERMINED in this text): a
call here is an app's call like any other and falls under the app's
approval and budget in Home. Posting an offer to a host is no
transaction and costs no fuel. WHAT IS METERED, FOR THE APP THAT ASKED,
and shown with its budget: the bytes it has waiting in the outbox (kept
bytes, charged by the host to the account); its guests' reads (Home
knows which app each file is of from its own manifest; the host's
statement must then give guests' reads FOR EACH ITEM, not one figure:
`guest_out` becomes a list by content id); and the requests made for
it, where a post that carried several apps' updates (the 2 seconds of
gathering) is counted to each of them in part. NOT IN ANY APP'S BUDGET,
the account's own: what the receiver's side holds for an app until it
says `done`, the looks at the inbox, clears and acks. An app over the
limit the person set gets `over-budget`. WHAT GOES ON CHAIN (7) IS A
TRANSACTION, Home's own: a paid slot for a notice and a move of the
outbox link are counted to the app whose send needed them (in parts
where one transaction served several); blocks pinned in the chain's
Files to the app that `put` them; and Home's own part (clears, acks,
the coordinator's store) to the account's "mail on the network" budget,
a figure of the person's with a default Home proposes.

**A duty of every app that keeps blocks at a host ("The live set"):** a
block stays only while a root of the app names it (it was adopted) or an
outbox hold names it. A block an app means others to read (a read level
other than "the owner alone") must be named in the app's manifest, or
carry a hold: the host takes a permission only for a LIVE block, and a
block stored and never adopted is freed after the host's window.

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
  that as it checks any (the receiver is its own customer), so "they
  wrote to me first" is shown, not claimed. It lifts ONLY this count,
  for as long as that offer lives; the bucket above still holds. (Under
  key agreement a host cannot check it, and its other form is in 1.)
  A post answered 409 for a sequence the host already holds is not
  counted either (1). SO A PERSON WHO FETCHED FROM MORE THAN 50 SENDERS
  AT ONE HOST IN A DAY CAN STILL ACK EVERY ONE OF THEM: each ack is a
  post to somebody whose live offer to them it carries;
- AT THE SENDER'S OWN SIDE, KEPT BY HOME: EACH APP HAS A SHARE of the
  account's 50 new receivers a day (default 10 an app), so one app
  cannot take the day from the others; and no app reaches a new
  receiver without the person's yes (3A);
- THE BUCKET IS NOT A QUEUE OF OFFERS: Home keeps ONE pending top block
  for a receiver and posts it when a post is to be had, so an app that
  used the 30 delays the others by ten seconds at most, and nothing an
  app sent is dropped for it;
- an inbox holds at most 1,000 entries (256 KB) FROM SENDERS NOT ON ITS
  `only` LIST; entries from accounts on that list are counted apart (at
  most 256), so strangers cannot crowd out the people an account has
  named;
- THE RECEIVER'S RULE, kept at its host by its signed order (`InboxRule`,
  1): senders it REFUSES (at most 256), and `only` (at most 256): with
  `only_these` set nobody else can post; without it the list still marks
  who is counted apart. A refused sender is answered exactly as for a
  full inbox. REFUSING HAS TWO SIZES, and Home offers the smaller first:
  "<app> from <sender>" (kept by the receiver's COORDINATOR alone: that
  line is not taken, the sender's app is told `declined`; it costs the
  host nothing and the host is told nothing), and "everything from
  <sender>" (the host's refuse list). One app's act does not get the
  person refused in every app unless the receiver chooses that.
  THE COORDINATOR KEEPS THE ACCOUNT'S COPY in its own store
  and, when it opens, asks the host for the rule it holds and posts its
  own again where the host has none or an older one: a host that lost
  its `mail` state must not silently let refused senders back;
- the host takes offers only for an account that lists it.

**A host that gives no free slot sends the sender to the chain's paid
slot (the owner's rule), and what that costs is accepted.** "Full" (and
a refusal or a cap, which look the same), a host that is down or does
not answer, no host at all: the sender's coordinator posts the notice
in the chain's inbox instead (7), at the ordinary cost of a small
transaction and a row of 20 bytes. SAID PLAINLY, because
an earlier draft called it a blocker: whoever fills a person's inbox at
a host, and a host that goes silent, make each honest sender pay that
fee and put on record that it wrote to that person. The owner's
judgement: one slot for a sender, a small fee, "not an issue". What
keeps it small: it is ONE slot for the pair however much is sent (7);
a slot is taken again only when it has expired or the receiver cleared
it; and the receiver's
host inbox holds a thousand entries, so filling it costs the filler a
thousand accounts.

WHAT BOUNDS A SENDER ON CHAIN IS WHAT IT PAYS, the owner's word, and
nothing else is counted there: NO count of "new receivers a day" is kept
on chain (it would be a row for every account that ever sent, read by
nothing else); the person's own budget (3A) bounds what an app can
spend; and the receiver's refuse list makes a refused sender's paid
slot worth nothing. WHAT A RECEIVER CAN DO TO A SENDER THERE: clear at
once, every time, so that each send to it buys the slot again (7). That
is bounded by the sender's budget and by Home, which buys a slot for one
receiver again at most once a day and then says the mail is waiting. A
RECEIVER WITH NO FUEL loses nothing: it reads for nothing; it cannot
clear (its slots expire) and cannot ack, so its sender sees "not yet
received" and keeps pinning until the expiry.

NOT DETERMINED, and the bound rests on it: WHAT AN INVITATION COSTS.
Nothing above bounds a person who makes many accounts and posts from
each; the invitations are the only bound, and this text does not know
their price or their limit.

Free, and bounded only by the counts above: a sender's posts (each a
small write under the `mail` root's own writer, not the chain's or the
other services'). THE COUNTERS ARE AT THE STORE'S DEFAULT DURABILITY: a
host that loses power starts them again from what last reached its disk,
so a sender may get up to one more day's allowance after it. Accepted.

### 6. What each party learns, on each path

"The pair" is: that this account has something for that account. NOBODY
BUT THE TWO ACCOUNTS LEARNS IN WHICH APPS, OR WHAT, on any path.

HOW THE NOTICE TRAVELS:

| | Direct (both online) | A host's inbox (free slot) | The chain's inbox (paid slot) |
|---|---|---|---|
| The receiver's host | nothing | THE PAIR, when, how often it changes, the total `bytes`, where the sender pins, the folder's content id; when the receiver looks and clears; whom it refuses; both network addresses | nothing |
| The chain (every node, for good, in its history) | nothing | nothing | THE PAIR and when the slot was taken, renewed or cleared, and when each of the two moved its outbox link. NOT how much, not for whom a link moved, and no count of messages: the ack is not in the slot (7) |
| The introducer of the direct channel | that the two connected | nothing | nothing |
| Each of the two | the other's network address | nothing more | nothing more |

WHERE THE CONTENT IS PINNED:

| | Sent directly | At a host of the sender's | In the chain's Files (a sender with no host) |
|---|---|---|---|
| The sender's host | nothing | that the sender keeps these blocks and which accounts are their guests (THE PAIR; for a group, its members); sizes, number, rhythm; when each guest fetches, how much, from which network address | nothing |
| The chain (every node, for good) | nothing | only THAT THE SENDER PUBLISHED A NEW OUTBOX LINK, and when, where a receiver on the chain's inbox must see a change (7). Not for whom | the sealed blocks themselves, their sizes (to the padding's step) and times; NOT the receivers (the blocks name no guest, 7). A sealed block on chain can be kept by anybody for the day a key leaks |
| A host the receiver reaches to fetch | n/a | the receiver's network address and the moment, every time, for every sender there once allowed (3) | nothing: read by query at the receiver's own node |

AND IN EVERY CASE:

- THE RECEIVER'S HOME learns which apps a sender wrote in, and the sizes;
  not the content (it has no app's key). AN APP learns its own
  sub-folders and nothing of any other app's.
- THE SENDER, WITH NO ACK: `GET /v1/outbox` at its host shows what each
  guest was answered, and so roughly when a receiver fetched.
- WHAT AN ACK TELLS, AND TO WHOM. An ack is the PAIR'S figure `acked`
  ("I have everything of yours up to this sequence", 8) in an offer
  going back. It names NO app, NO message and NO file: an app's ids are
  never told to the coordinator (3A), so they are in no ack. THE HOST
  IT IS POSTED AT (a host of the first sender's) learns the pair the
  other way round, when, and the figure: so both hosts know who writes
  to whom, as they do from the offers, AND ROUGHLY HOW MANY UPDATES THE
  PAIR HAS EXCHANGED IN ALL (the sequence counts every app's updates of
  the pair, gathered for 2 seconds, so it is updates and not messages,
  and not for which app). That is new against an offer alone, and it is
  less than the chain's mailboxes show today, which show every message
  to everybody. OVER A DIRECT CHANNEL the ack is a message between the
  two coordinators and no host sees it. ON THE CHAIN'S PATH it is inside
  a sealed top block under the receiver's own link (7): the chain sees
  that the receiver's link moved and not that it was an ack, nor the
  figure. A "read" or "delivered" an APP shows is the app's own, in its
  own sealed files; the coordinator's `received` is for a sub-folder
  and reaches the sender's app from its own coordinator, not from a
  host.
- WHAT HOSTS CAN STILL GUESS: not the apps' NAMES, but roughly HOW MANY
  and how busy each is, from the number and rhythm of blocks. The top
  block is filled up to a ladder (2) so its size does not count them.
- WHOEVER CAN FETCH A SENDER'S DIRECTORY (7: a signed-in account that
  knows its content id; whoever runs a node knows every one) learns ITS
  SIZE STEP and THAT THE LINK MOVED, and nothing more: every entry is
  different in every version, and no content id can be read out of it.
- ON A CHAIN, "LEARNS" MEANS PUBLIC AND PERMANENT: default deny keeps
  rows from apps and other accounts, NOT from whoever runs a node, and
  the actions that wrote them stay in the history after the rows go.
- NOT DONE: hiding the sender from the receiver's host or from the
  chain's inbox. One slot a sender, the caps and the refuse list all
  need the sender known.

### 7. The chain's inbox and outbox, which every account has

The owner: "the chain itself hosts an inbox and outbox for every user...
it takes a single outbox IPFS link on chain and the user can publish all
of their outgoing messages... the inbox takes 1 slot per sender small
fee for on chain so not an issue."

ONE SMALL SERVICE (called `mailbox` here; Rust). EVERY ACTION IS TAKEN
ONLY FROM THE ACCOUNT IT IS ABOUT: a row is an account's because that
account SENT THE TRANSACTION. No proof of a coordinator's order is
checked on chain, whichever way of authenticating is chosen (1), and
nothing made for a HOST is any good on chain: no third party, the
receiver's host included, can put a pair on chain. REPLAYS ARE
IMPOSSIBLE: a transaction is taken once by the chain's own rule and the
service checks no order or proof, so there is nothing to play again.

**The tables. Two, and one index more; nothing else is kept.**

| Table | Key | Fields | Bytes of fields |
|---|---|---|---|
| `Link` (the outbox) | `account` | `account: AccountNumber` (8); `root`: the content id of the account's directory (36, as everywhere here); `at: AccountNumber` (8): the registered HOST's account where it is pinned, or the zero account for the chain's own Files; `version: u32` (4): THE NUMBER OF THE BLOCK THAT WROTE THE ROW, stamped by the service | 56 |
| `Slot` (the inbox) | `(to, from)`: `to` first, so a receiver reads its own in one range; a sender needs only point reads | `to: AccountNumber` (8); `from: AccountNumber` (8); `expires: u32` (4): a TIME, seconds since 1970, as the chain's blocks say time | 20 |
| `Slot`, second index | `(expires, to, from)` | the same rows, in the order `sweep` takes them | |

Rows are pssz, as every table's. NOT KEPT: an ack, a sequence, a count
of messages, a size, a day's count for a sender, a setting, a fee.
`at` is an account and not a domain: the receiver takes the host's
domain from the registry and verifies it as for any host (3). THE
SERVICE CHECKS `at` AGAINST NOTHING, ON PURPOSE: a wrong host harms only
the sender's own mail. As packed, a row is one byte more than its
fields (57 and 21), and the bytes of every action and row are pinned in
the service's tests.

**The actions. Four.**

| Action | Who may send it | What it does, exactly |
|---|---|---|
| `link(root, at)` | the account (the transaction's sender) | writes the sender's ONE `Link` row. THE VERSION IS NOT THE SENDER'S TO SAY: the service stamps the row with the number of the block. So a version never repeats and never goes back, ACROSS A DELETE AND A NEW LINK TOO. ONE LINK A BLOCK for an account: where the row was written in this block, a second link, and a delete, are refused (Home gathers anyway). A `root` of all zeros DELETES the row (an account that stopped sending keeps none), and it is truly gone. A DELETE AND THEN A LINK IN ONE BLOCK ARE BOTH TAKEN (the row that would refuse the link is gone; refusing it would need a third kind of row to remember the delete): either way AT MOST ONE ROOT IS EVER WRITTEN WITH A BLOCK'S NUMBER for an account, which is all `clear` rests on. `root` is checked for its length only, as `at` is not checked: a root that is no content id harms only the sender's own mail |
| `notify(to, expires)` | `from` = the transaction's sender, nobody for it | writes the ONE `Slot` (to, from): "look at my outbox link". UPSERT: a slot that is there, expired or not, is replaced, and that is how it is renewed. `to` must be an account that exists and not the sender; `expires` must be after the block's time and at most NINETY DAYS after it. It says nothing else. NOT sent for each message: only where the sender has no slot there |
| `clear(entries: [(from, version)])`, at most 200 | the receiver (the transaction's sender is `to`) | for each entry: deletes the slot (sender, `from`) ONLY IF `from`'s link is AT OR BELOW `version` (or `from` has no link). A slot whose sender has moved its link past what the receiver says it handled STAYS, silently: there is something new under it. AND THE RECEIVER'S OWN EXPIRED SLOTS: beside what it names, a clear deletes up to 8 slots at the sender that are past their expiry (found among the first 64 of its slots by `from`); an expired slot is answered by no query, so nothing is lost with it |
| `sweep(n)`, n at most 64 | anybody | deletes up to n slots past their expiry, oldest first, by the second index. For what the two parties left (below) |

- NO EVENTS: `mailbox` emits none. An event of `notify` or `clear` would
  hand the pair and the time to whoever reads events.
- WHAT A SENDER PAYS, "the small fee": THE ORDINARY COST OF ITS OWN
  TRANSACTION AND OF THE ROWS IT WRITES (fuel and storage, as for any
  action), and nothing of this service's own: no price, no payee, no row
  or event for a fee. The service decides nothing about billing; the
  chain bills and credits the account whose transaction it is. THE
  SIZE, MEASURED (the service's tests hold both figures): A SLOT IS TWO
  ROWS, the row and its entry in the index by expiry, 48 bytes of key
  and value each, BILLED AS 138 BYTES in all (not the 21 of its
  fields); a link is one row of 76 bytes, billed as 110. THE CONSENT
  WORDS SAY THOSE FIGURES: "a notice to @bob keeps 138 bytes on the
  network until it is cleared or runs out (ninety days at most)". What
  a byte costs in tokens is the chain's price at that moment, NOT
  DETERMINED here.
- WHAT THE CHAIN GIVES FOR A DELETED ROW, AS IT BILLS TODAY (read:
  `packages/system/VirtualServer/service`, the settlement): of the
  bytes a transaction removes, as many as the transaction's sender has
  bytes paid for count as its own and join ITS RESERVED DISK (room it
  may fill again at no cost); the rest go to the pool shared by all
  accounts. NO TOKENS ARE PAID to anybody, and nothing goes "back to the
  payer". So a receiver that clears gets room; a stranger with nothing
  stored who sweeps gets nothing and pays for its transaction. THE
  OWNER'S STANDING RULE, "credit to the deleter plus a share to
  everyone", IS THE RULE INTENDED; it is not what the chain does today
  (today: room to the deleter, the rest to everyone's pool, no tokens),
  and it is the chain's to change, not this service's.
- SO EXPIRY HAS OWNERS WITH A REASON, and nobody is counted on to sweep
  for nothing: THE SENDER's next `notify` to the same account replaces
  its expired slot (the same rows, nothing added); THE RECEIVER's
  `clear` also deletes up to 8 expired slots at itself, which gives it
  room and keeps its own list short (the plugin's `my_slots` asks for
  ten pages at most, and the service ends a page after 400 rows read,
  expired ones among them); `sweep`, by anybody, takes what those two
  left, and whoever runs it does so for the network's sake.
- NO CAP ON THE SLOTS OF ONE RECEIVER: what a sender pays is the bound.
  It costs the receiver nothing on chain.

**Reads: default deny, by who asks.** The query service knows the asker
as every query service here does (the signed-in session of the request);
with nobody signed in it answers nothing.

| Query | Answered to | Answer |
|---|---|---|
| `mySlots(after, first)`, at most 100 at a time | the asker, of its own | the slots TO the asker that have not expired: (from, expires), by `from` |
| `sentSlot(to)` | the asker, of its own | the asker's slot at `to`, where it is there and has not expired |
| `link(account)`, `links(accounts)` (at most 64) | the account itself; and an account X WHERE A SLOT (X, account) IS THERE AND HAS NOT EXPIRED | (root, at, version) |

A LINK IS NOT TOLD TO EVERY SIGNED-IN ACCOUNT: only a receiver on the
chain path needs it, and the service sees who that is (a receiver at a
host is handed its root in the offer). Otherwise anybody could watch any
account's `version` and learn "this account just sent to somebody". A
slot past its expiry is answered by no query, swept or not.

**Who may put these actions in a transaction, on the person's device.**
The chain's check is only "the transaction's sender", so the rest is
the client's, and it holds by the tree's own rule, READ, not assumed: a
plugin's action names NO service (`psibase_client_plugin::host::Action`
is a method and its packed arguments; "the service is the plugin's;
neither can be said otherwise"), the host stamps the calling plugin's
own, and it refuses another service's action for a page and under a
standing permission (Supervisor, `host/consent.ts`). SO ONLY THE
`mailbox` APP'S OWN PLUGIN CAN ADD A `mailbox` ACTION, and no app's
plugin can add one by itself. That plugin takes its calls FROM THE
COORDINATOR AND FROM NOBODY ELSE: the caller the host stamps must be
Home's own page (the dock), as the Hosts plugin's changes are for its
own page only; not Home's plugin, not any other app's page or plugin.
In a terminal: clpsi's coordinator, and the person's own `clpsi call`,
which is the person. WHAT IS SIGNED WITHOUT A QUESTION EACH TIME (a
`notify` within the budget, a gathered `link`, a `clear`) goes under ONE
STANDING PERMISSION OF THE `mailbox` PLUGIN that the person gave
beforehand (2 below, "do not ask again", with the budget of 3A): nothing
is signed unasked that the person did not approve in advance. Not
determined: how the terminal's coordinator is told apart from a script
of the person's; they are the same person.

**One link, and every outgoing message under it, without the link
telling who they are for.** The outbox root is a small block, THE
DIRECTORY. It lists ONLY THE RECEIVERS ON THE CHAIN'S INBOX WITH
SOMETHING NOT YET ACKED (one who took the notice at a host has the root
from the offer and is not in it). Its form:

- A SALT of 16 random bytes, NEW IN EVERY VERSION, at its head;
- then n ENTRIES of 52 bytes, in the order of their first 16 bytes, n
  one of 8, 16, 32 ... 1,024 (about 52 KiB at most; a sender with more
  than 1,024 such receivers at once keeps the rest waiting, and Home
  says so). An entry is:
  - a TAG, 16 bytes, derived from the secret the sender's and the
    receiver's `pair` keys agree on (the label's keys, 1; an agreement,
    not a signature, so it keeps to "the encryption root never signs"
    under either way of authenticating), the two account names, the word
    `directory-tag` AND THE SALT;
  - the content id of that receiver's top block, 36 bytes, XORED with 36
    bytes derived the same way under the word `directory-id`;
- THE REST IS FILLER: 52 fresh random bytes an entry, made anew in every
  version.

So every entry, real or filler, is different in every version; no
content id can be read out of the directory by anybody but its receiver
(nobody can ask a store "do you have this id" to tell real from filler);
and no entry can be followed from one version to the next. The receiver
derives its tag for this sender and this salt, finds its entry, and
unmasks its id: one derivation for each sender it reads. A watcher
learns the size step and that the link moved (6). The derivation is the
key design's (6D), not a new one. UNDER ITS ENTRY A RECEIVER FINDS
exactly the folder of 2: the top block sealed to its `seal` key, the
apps' sub-folder blocks, the files.

It is pinned where everything else of the sender's is, NOT sealed, at
the read level SIGNED-IN ACCOUNTS. AT A HOST A READ OF IT IS THE
READER'S OWN TO PAY, by the standing rule (the signed-in user pays, 4):
it is not a guest's item, nothing of it is billed to the pinner however
many accounts ask or however often the link moves, and K (2) does not
apply. The version before is dropped when the new link is in a block; a
reader that asks for one that is gone reads the link again. TWO DEVICES
of one account: the directory is made from the coordinator's manifest,
which is merged before it is written (2), so whichever device writes
the link last writes what both knew; two in one block, and the second
is refused and tries again in the next.

WHEN THE LINK ON CHAIN CHANGES, AND WHAT THAT COSTS. A receiver who got
its notice in A HOST'S INBOX is handed its folder's root in the offer
itself and never needs the link. So the link is moved ONLY WHEN A
RECEIVER ON THE CHAIN'S INBOX MUST SEE A CHANGE, and then ONE `link`
transaction serves every such receiver at once: this is the owner's "a
single outbox IPFS link ... all of their outgoing messages". Home
gathers: at most one `link` in a stated time (default one a minute while
something waits; the person's setting), so a burst of messages to many
people on the chain path is one small transaction. Every receiver on
that path fetches the new directory, though it changed for one: a few
KiB each, at its own cost.

HOW A RECEIVER READS THE CHAIN PATH. At a look its coordinator asks its
own node for its slots (`mySlots`, by pages; slots of accounts that are
not contacts are looked at less often, every ten minutes by default)
and, for those, the senders' links (`links`). Where a link's version is
ABOVE the one it last handled, it fetches the directory from
where it is pinned, finds its entry, and where the top block there is
not the one it handled, fetches as in 3. Reading costs the receiver
nothing on chain.

A CLEAR MUST NOT LOSE MAIL, and here is why it cannot. The slot says
only "look at my link", and a receiver reads links only of senders it
has a slot from. So:

1. THE RECEIVER CLEARS WITH THE VERSION IT HANDLED: `clear([(S, 5)])`
   when everything under S's link at version 5 is fetched and its store
   said durable. If S has moved to 6 by the time the clear is applied,
   the slot stays and the next look finds 6. REQUIRED OF THE RECEIVER'S
   COORDINATOR (Home; clpsi's): IT CLEARS ONLY AGAINST A LINK IT READ AT
   A FINAL BLOCK. A version is a block number of ONE history: on another
   fork the same number can carry another root (two devices of S each
   send a link for block N; R reads device 1's root at N on a fork that
   does not last and clears N; the chain settles on device 2's root at
   N; the clear deletes the slot of a root R never read). Read at a
   final block, the root under that number is the only one there will
   ever be. (A look ahead of finality may fetch early; it must not
   clear.) The service checks none of this, and cannot.
2. THE SENDER LOOKS FOR ITS SLOT: after each of its `link` transactions
   is in a block, and whenever it opens, the sender's coordinator reads
   `sentSlot(to)` for each receiver with something not yet acked on the
   chain path. Gone (cleared or expired) and not acked: it sends
   `notify` again. (Once a day for one receiver at most, then Home says
   the mail is waiting: 5.) REQUIRED OF THE SENDER'S COORDINATOR, AND
   HOME'S TO DO: the `mailbox` plugin's `set_link` sends one `link` and
   returns; it reads no slot and sends no `notify`. THE RE-READ AFTER
   EACH LINK IS HALF OF WHAT KEEPS MAIL FROM BEING LOST (a clear that
   lands before the link in one block deletes the slot, the link is
   written, and nobody is told unless the sender looks), so it is in
   Home's tests when Home is built, not optional.

Either the clear was applied before the link moved, and the sender,
looking after its move, finds no slot and buys it again; or after, and
the clear did nothing. No order of the two loses the notice. THE ORDER
THAT WOULD HAVE LOST IT, had the version been the sender's own counter
starting over after a delete: S's link is at 50; R reads it and sends
`clear([(S, 50)])`; before that lands S deletes its link, links again
at 1 with new mail and notifies; the clear lands, 1 is at or below 50,
the slot goes, and nobody looks. With the block's number the new link
is above 50 whatever happened in between, and the slot stays. The
service's tests run exactly that order.

THE SEQUENCE OF A PAIR AND THE ACK, ON THIS PATH, ARE INSIDE SEALED TOP
BLOCKS, NEVER IN A ROW OR AN ACTION: a slot is not rewritten for a
message, and an ack on chain as a number would put the pair's count of
messages in the history for good, in steps. So `notify` carries no
`acked`. THE ACK GOES BACK AS MAIL GOES: the receiver's coordinator
writes its top block for the sender (`acked` and which lines were not
taken, 8), enters it in ITS OWN directory, moves ITS OWN link, and holds
a slot at the sender (one `notify`, if it has none there). What the
chain sees is that the receiver's link moved; not for whom. The
receiver's guard (1) is the same.

**A sender with no host pins in the chain's own Files.** "The sender
picks where they will pin." With no host that is the network's own
Files (the `ipfs` service), and `at` is the zero account:

- the directory, the top blocks, the sub-folder blocks and the files
  all at the read level SIGNED-IN ACCOUNTS; all but the directory
  SEALED. Two separate things, as always: any signed-in account may be
  handed the bytes; only the receiver can read what they say. They are
  NOT put at the list level with their receivers named, because on
  chain that list would publish the pair (and a group's members) for
  good;
- the sender pays for the storage as for anything it keeps in Files,
  and whoever deletes gets what the chain gives a deleter (as for a
  slot, above: today room, not tokens). Reads are queries
  at each reader's own node and bill nobody: "one time" has nothing to
  bound here, and guests are not named;
- blocks are filled up to the "Hide message length" ladder before they
  are sealed (the sender's setting, default on), as Chat's and Mail's
  chain mailboxes do today;
- WHAT IT COSTS IS THE CHAIN'S PRICE FOR STORAGE, which this text does
  NOT DETERMINE. Proposed, as settings kept by Home (it is the person's
  own money; the chain enforces neither): up to 64 KiB a message and
  1 MiB in all sent this way without asking; above that "too large to
  send without a host", with the way out;
- THE COORDINATOR'S OWN STORE of such an account (its manifest, the
  guard rows, what was fetched and not yet taken by an app) is in the
  account's own space in the chain's Files too, sealed to itself, where
  every device of the account reads it. WHAT IT HOLDS FETCHED AND NOT
  YET TAKEN IS AT MOST 1 MiB IN ALL for an account with no host, counted
  apart from the 1 MiB it may send, in place of the figures of 3 (100 MB
  a contact is not chain storage); above it an entry is left where the
  sender pins, uncleared and unacked, as for a full store (3);
- WHEN IT IS DELETED, AND THE GAP: the sender's coordinator unpins at
  the ack or at the expiry it set itself (ninety days at most). FILES
  HAS NO EXPIRY OF ITS OWN (read: `packages/user/Ipfs/service`: only the
  owner's `unpin(path)` takes a path away; `collect(max)`, which anybody
  may call, releases only what was already unpinned). So if that
  coordinator never opens again, ITS BLOCKS STAY IN STATE, at its own
  account's cost, for good: UNTIL FILES HAS AN EXPIRY, A NO-HOST
  SENDER'S BLOCKS STAY. WHAT IS ASKED OF FILES, NOT BUILT AND NOT
  MINE TO BUILD: a path may be given an expiry when it is set, and
  anybody may unpin a path past its expiry (with what the chain gives
  a deleter), the way `sweep` does for slots. Until then "nothing stays
  for ever in state" is true of slots and NOT of blocks in Files. They
  stay in the chain's history regardless.

WHAT A RECEIVER ON THE CHAIN PATH PAYS: nothing to read. A `clear` (at
most one a day, or none: slots expire). And for the ack, where the
SENDER has no host that gives the receiver a free slot: a small top
block pinned, a move of its own link, and, once, a slot at the sender.
Home gathers acks (at most one link move a day for acks alone). These
are for no one app and are paid from the account's "mail on the
network" budget (3A); when it is used up Home stops clearing and acking
on chain, says so, and mail stays where it is pinned, unacked.

THE FOUR CASES:

| The receiver's host gave a free slot | The sender pins at | On chain |
|---|---|---|
| yes | a host | NOTHING |
| yes | the chain's Files | the sealed blocks; not for whom |
| no | a host | the slot (THE PAIR), and the sender's link when it moves |
| no | the chain's Files | both of the above |

WHAT THE PERSON IS TOLD: the first time a notice of theirs would go
through the chain they are asked, ONCE, with what it costs and with the
pair it would record, whether the receiver is a contact or not (3A);
after that each one is said after the fact, with the pair. A person
with no host is told once, when they first send: "You have no host:
what you send to people who are offline is kept on the network itself,
sealed, for what the network charges, and stays in its history."

DIRECT DELIVERY STAYS FIRST in every case (3).

### 8. When the sender clears its outbox

An item stays until the sender clears it (2). "The receiver cleared its
entry" is said to the receiver's host, not to the sender. WHAT TELLS THE
SENDER IT MAY CLEAR IS THE ACK RIDING AN OFFER BACK: `acked` in the
receiver's offer to the sender ("I have dealt with everything of yours
up to sequence N"), raised only after the receiver's store has said the
write is durable (3).

THE ACK IS A LINE'S. One root holds several apps' lines, and they do not
all fare alike: one is taken, one is over a figure, one is for an app a
stranger named. So `acked` says the root was DEALT WITH, and the
receiver's top block back to the sender (sealed to the sender, so the
hosts learn nothing) says, for that sequence, WHICH LINES WERE NOT
TAKEN. An offer that carries only that has a top block and so a root
that is not zero. On an ack the sender's coordinator tells each app
whose sub-folder was in that root `received`, or `declined` for a line
not taken (3A). Nobody is told "received" for mail that was dropped,
and one app's refused line does not hold the others' as "not yet
received".

An app then offers a line without what was received; the coordinator
writes the new top block, which `replaces` the old, and drops, by its
own signed drop, every file that no line of any receiver names any more
in the MERGED MANIFEST (2: the lists are there; the top blocks it
cannot open, being sealed to the receivers).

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
mail on chain is the ONE form of 7 (the `mailbox` service's slot and
link, the coordinator's), for every app: Chat's `send`, `ack`, `sweep` and its head, body and inbox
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

DECIDED BY THE OWNER: the order (a key on chain, direct first, then
inbox and outbox); one or more published hosts; a chain inbox and
outbox for every account; "use their provider if they give you a free
inbox slot, else post to chain for a paid inbox slot"; one outbox link
on chain; one entry for a pair of accounts, coordinated by Home, each
app handed only its sub-folder; who pays a guest's fetch; an item stays
open until the sender clears; a `mail` top root of its own.

KEPT FROM THE REVIEWS (`notes/inbox-design-review.md`, `-2.md`,
`-3.md`), being contradicted by nothing above:
the reserved label and its one operation set; two-layer sealing; the
pinner's bill counted before the send, capped at K × size; the
receiver's held-copy figures, with an entry left uncleared above them;
Home's one question for each (app, new receiver) and each app's share
of the day's new receivers; app-local handles, the checks on `files`,
`replaces` and `read`, who the asker is on each path; the ack by line
and only after a durable write; one top block for a sequence; a `put`
swept after 24 hours; chain actions taken only in a transaction of the
account they are about; an expiry on every slot. FROM THE THIRD: a
`clear` that names the version handled, and a sender that looks for its
slot; no ack and no count in a row or an action; the tables and keys
listed; `notify` an upsert with its checks; a link told only to an
account holding a slot from its owner; no events; who may add the
actions; "the fee" as the ordinary cost and nothing more; a salt in
every version of the directory, with tags and ids masked; at most two
of the receiver's hosts and ten seconds in all, a new host asked about
once; the person told once before the first notice on chain.

WITHDRAWN, by the owner's restatement: one inbox host; hiding it;
`no-inbox`; "a full inbox never leads to the chain" (the first review's
second blocker: the owner accepts the small fee; the caps stay at a
host, and on chain what is paid is the bound); the chain only for an
account that named it; bodies as rows of the mailbox service; a count
of new receivers a day kept on chain; `acked` in `notify`.

NOT TAKEN FROM THE REVIEWS, with the reason: "at most one open request
per part" (the service cannot know when a request ended; the count
before the send does the work); dropping the receiver's `clear` on
chain (kept, as a list).

WHAT OF THE HOSTS CODE AS BUILT (c876ec506d, afcdec1a5c, 7eaf4fdafe)
HAD TO CHANGE FOR THIS, AND HAS (8c1e520f3d, tested on chain, in the
plugin and in the terminal view):

- `hostsOf(account)`: answer THE WHOLE LIST, in order, to any signed-in
  account (today: the whole list to the account, to others only what
  was shown plus the inbox host). Somebody not signed in: nothing, as
  now.
- `setInbox`, `hideInbox`, `inboxOf`, `myInboxHidden`, and the row's
  `inbox` and `inbox_hidden`: REMOVED. So are `showHosts`, `myShown` and
  the row's `shown`: there is nothing left to show or hide of a
  published list. The plugin's `inbox_of`, `set_inbox`, `hide_inbox`,
  `show_hosts` go with them; the terminal view's line "Others write to
  you at ..." becomes the list itself.
- `deposit` and `drawn`: UNCHANGED (the account and the host named).
- The `MyHosts` row loses three fields; no event changes.
- NEW, in another service (`mailbox`), not in Hosts: the chain's slots
  and links (7).

NOT DETERMINED: what an invitation costs (5); what a transaction, a
row and storage in the chain's Files cost, and the exact rule of the
storage credit (7); how a terminal's coordinator is told apart from the
person's own script (7); what #2531's approval covers and
an app's default budget (3A); whether a chain snapshot holds node-local
state and whether one section may write a named root and `subjective`
together ("Where it is stored").

FOR THE OWNER:

1. How offers, clears, rules and permissions are authenticated: key
   agreement, or the statement key (1; the key design's 6D).
2. "One time" read as a bound on what the pinner pays (K = 2), with
   access open until the sender clears.
3. The whole list of an account's hosts readable by every signed-in
   account: that is what "published on blockchain" is taken to mean,
   and it tells every signed-in account where a person keeps files.
4. The figures: the bucket (30, one every 10 seconds), Home's 2 seconds
   of gathering, one outbox link a minute, 50 new receivers a day at
   hosts and 10 an app, 1,000 entries, what a receiver holds unread (100 MB a
   contact, 10 MB a stranger, 100 MB all strangers), the look every 30
   seconds, 30 days of a dropped host answering, ninety days on chain,
   64 KiB a message and 1 MiB in all in the chain's Files and 1 MiB
   held there unread, the first two of a receiver's hosts and ten
   seconds in all, a slot bought again for one receiver once a day.
5. Asked of Files, which is not this package: an expiry on a path that
   anybody may sweep (7). Without it, what a person with no host sent
   and never came back for stays in state.

BUILT: the `mailbox` service, its query service, its plugin and its
terminal view (`packages/user/Mailbox`; 7: two tables, four actions,
four queries), with chain tests. It is in no default set of packages,
and nothing calls it yet. Its plugin signs each transaction with the
person's yes; the standing permission for what Home gathers (7) is not
built. REQUIRED OF THE COORDINATOR AND NOT BUILT (7, "A clear must not
lose mail"): a clear only against a link read at a final block; the
sender's look at its slot after each of its links.

OPEN FOR THE BUILD: the orders `offer`, `clear`, `inbox-rule` and four
fields more on the permit; the dock's `pass` calls; at a host, a store
answered only when durable.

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

For each (account, app): the whole last `RootAck` (the `Root` with its
sequence, `previous`, bytes, files, time, and THE LIVE SET IT LEAVES:
`blocks`, `set`, and `delta`, the hash of the order's two lists; the
account's signature; the host's time, its measured bytes, its signature),
and usage as byte-milliseconds in the month. `Root`'s context is
`x-files.Root.v2` and the ack's tag `root-ack/v2`: nothing signed under
v1 verifies, and nothing of before is carried over (there was no
production host; scratch hosts are made anew).

WHAT THE SIGNED `set` IS AND IS NOT. It is the XOR of `sha256(block id)`
over the live blocks: enough for the two ends to notice that they
disagree (`mismatch`), which is all it is used for. IT IS NOT EVIDENCE
FOR A THIRD PARTY of which blocks an account kept: whoever chooses block
ids can find two different sets with one XOR (a linear problem, cheap for
a few hundred ids), and the account chooses its own ids. If receipts ever
lean on it (a host proving to somebody else what it was asked to keep),
`set` must become a set hash that resists that: a multiset hash over a
prime-order group (each id hashed to a curve point, the points added;
ECMH) or a product in a large prime field (MuHash). Either still adds and
removes one block in one step. That is a change of `Root` (a new
context), made then.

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

A NODE THAT STOPS BETWEEN THE MARK AND THE REMOVAL leaves a marked block
no pin names, which no store may ever come for. So the mark is written
together with a row of an index of removals not ended (`ToFree`), erased
when the removal ends; at each request the host ends up to a bounded
number of them, before it looks for blocks whose time has passed (and
that look is itself bounded, by rows read, not only by rows freed).
Tested by ending a request between the two (`test_stop_before_free`,
taken only by a host set up for tests): the file is still on the disk
after the release, and gone at a later request.

A FILE REMOVED WHILE A REPLY IS STILL SENDING IT: the reader gets the
whole file. Looked at on the head C++ node (2026-12-13, the land build
86e68a7d35, over the node's socket; `client/tests/live.rs` with
`LIVE_SLOW_READ`): a public block of 1,040,000 bytes; a reader at the
read door takes the first 4,096 bytes of the reply and stops; the owner
releases the block, and the node's owner's count of files on the disk
goes down by one while the reader waits; the reader goes on and receives
all 1,040,000 bytes, byte for byte, and the connection closes normally.
A reader who asks after the release is refused. So a reply that has
begun is not cut short and never carries other bytes; a release does not
wait for readers. WHAT THIS DOES NOT SAY: whether the node holds the
bytes in memory or an open file (either gives this), and nothing about a
file larger than a block (there is none: a block is at most 1 MiB).
THE SAME ON THE RUST NODE (psinode-rs of bytemaster/head be3028db54,
2026-12-13, the same test): the reader had the reply's head when the block
of 1,040,000 bytes was released and its file removed (the count of files
on the disk went 7 to 6); all 1,040,000 body bytes then arrived, byte for
byte, and the connection closed; a reader asking afterwards is refused.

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

`x-files` AS BUILT needs nothing new in the psinode binary. ASKED OF THE
NODE SIDE, NOT A BLOCKER: may a node-local service be run on a timer? It
has none, so a host that gets no request frees no disk meanwhile; the
charge is right regardless (it ends at each block's `free_at_ms`), and the
disk is freed at the next request from anybody. With a timer the host
would free at the time itself. (What is
DESIGNED above and not built does ask something of the node: a named top
root for `mail`, "Where it is stored", and a store answered only when it
has reached the disk, "Inbox and outbox", 3.) One limit of the binary
shapes a door: **a local service's answer can hand the node one stretch of
one stored file** (`X-Psibase-Send-File: <file>;<offset>;<length>`), and
each block is its own file. So one answer carries the bytes of one block:
a ranged read ends at its block's end, and a file of several blocks
is not sent whole in one plain `GET`. Players and this library read by
ranges, so nothing here waits for it. If the node later takes a list of
stretches, `GET /read/…` with no `Range` answers 200 with the whole file and
nothing else changes: it is the same door.

## Landing: what goes together

- THE FILES PAGE OF THIS BRANCH NEEDS COMMONAPI OF THIS BRANCH, installed
  first or in the same step. The page's bundle takes the content-id
  functions (`rawCid`, `cidText`, `fileTop`, …) from the network's
  `/common/common-lib.js`; a network whose CommonApi predates them serves
  a page that does not load ("Files cannot open inside this page" in the
  dock). Seen on the scratch chain, cured by installing CommonApi.
- Hosts before x-files: x-files reads the `Cap` table of `hosts`
  (`deposits::counted`), and its chain tests install the Hosts package.
- Deposits made before the cap count for nothing until the account sets
  one (`hosts.setCap`); there is no other path for them.

- THE NODE'S FILE STORE. The head C++ node keeps files for a node-local
  service: x-files of this branch was walked on it (store, ranged read,
  root orders, the repair, freeing after a two-second window; the files
  seen and gone under `<db>/files/x-files/files/`). The Rust node keeps
  them from bytemaster/head 3589d50cca on. x-files was walked on it at
  be3028db54 (2026-12-13): the same walks, ranged reads and the window
  included, and the walk from a browser. Its files are under
  `<node dir>/state/files/x-files/files/<2 characters>/` (`pending/`
  beside it, empty after the walks), and the number of files there was
  the host's own count (`GET /config`, `disk.files`) when looked at.
- x-files' chain tests build the KeyRoots service, which must be on head's
  host forms first (`call_or_abort(sender, service, method, args, flags)`;
  no `get_result_bytes`).

## Not built

(Deposits, what an account has paid ahead, and refusing what is over it
ARE built: "What an account may run up". The feature name `charge` stays
reserved and is listed by no host.) A reader's address for a plain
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
3. On each node, `POST /config` (through the socket) names the account.
   With the node's vault open, `GET /config` then shows the host's key
   (the vault made it), and that is the one to publish with `setKey`;
   `published` says when the chain has it.
   The node is served over https only, on loopback, under a name below
   `.localhost` (`host = psihosts.localhost`, `listen =
   https://127.0.0.1:<port>`, a `listen` for its socket, `tls-cert`,
   `tls-key`: all in the node's config file before it starts), with a
   certificate of a development CA for `<name>.localhost` and
   `*.<name>.localhost`. (Until 2026-12-13 the names were under `lvh.me`,
   which an outside name server answers; no longer.) A browser resolves
   names under `.localhost` to this machine by itself; the system resolver
   of macOS does not resolve sub-names of `localhost`, so every other
   client goes through the node's socket.
   The CA is trusted by nothing but the test's own clients: `curl
   --cacert`, node's `NODE_EXTRA_CA_CERTS`, a headless Chromium told the
   certificates' public keys (`--ignore-certificate-errors-spki-list`); it
   is put in no keychain and no browser profile. The command-line tool goes
   through the node's socket.
4. The walk without a browser, the Rust store and the logs against the node:
   `packages/local/XFiles/client/tests/live.rs`, run with `XFILES_LIVE=1`
   and the `LIVE_*` variables its head names (the account's key roots
   published from `LIVE_SEED` first: the built example `key_roots` of the
   wire crate prints them from the seed; a test tool, never part of a
   node or a page). The supervisor is the test broker and
   the way out is `curl` to `POST /v1/as`; everything else is real.

SINCE THE LIVE SET (the same test on the head C++ node over its socket, no
TLS): a session opens in 3 requests (`/whoami` first, for the window); an
append is 3 requests and EXACTLY ONE signature (there is no drop order),
9,104 bytes sent on average over a tail of 53 appends (the order's two
lists ride in the root update); the merge is 19 requests, 318,229 bytes
and one signature. The table below is of before the live set and is kept
for its sizes, which did not change.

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
