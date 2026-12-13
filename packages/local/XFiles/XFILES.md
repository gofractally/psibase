# x-files: a host's store of people's files

`x-files` is a node-local service every host runs. It is served at
`x-files.<the host's domain>`. It keeps, for each **(account, app)**:

- **blocks**: opaque bytes of at most 1 MiB, named by content id (CIDv1,
  sha2-256, codec raw or dag-pb: the profile `unixfs-v1-2025`, as `x-ipfs`
  and on-chain Files). A block is read only by the account that stored it;
- **a root**: the account's latest signed statement of what its tree is,
  with the host's counter-signature;
- **usage**: bytes and blocks kept, and this month's traffic.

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

## Doors

`GET` and `POST` only; bodies and answers at most 1 MiB; no redirect; no
cookie is read or set. `OPTIONS` is answered for any path.

Every record below is answered as pssz (`application/octet-stream`). To
`Accept: application/json` the same record is answered as psio writes it in
JSON (bytes as hex): for a page that only shows it (a session's token, a
list of blocks, the numbers). Whatever is **signed** (`ChallengeAnswer`,
`RootAck`) is checked from the pssz bytes, by the client plugin.

### Open to anyone

| | body → answer |
|---|---|
| `GET /ping` | → 200, empty, `Cache-Control: no-store`. For measuring the round trip. Nothing is recorded. |
| `GET /whoami` | → `WhoAmI { version, account, domains, key, block, block_ms }`. `account` is "" until the node's owner sets it. Unsigned: believed only with the two checks above. |
| `POST /challenge` | `Challenge { nonce: 32 bytes, domain }` → `ChallengeAnswer { signed: { account, domain, time_ms, nonce, host_nonce: 16 bytes }, signature }`. Signature: the host key over `sha256("psibase/x-files/challenge/v1" ‖ len ‖ pssz(signed))`. Refused unless `domain` is the domain the request came to **and** the account claims it on chain. `host_nonce` is good for one session statement for 2 minutes. |
| `POST /session` | `SessionRequest { session: { host, domain, account, app, expires_ms, host_nonce }, signature }` → `SessionAnswer { token: 32 bytes, expires_ms, block, roots_version }`. |

**The session statement** is signed by the account's signing key in `app`
(`app_sign`, context `x-files.Session.v1`, digest `sha256(pssz(session))`).
The host checks, in this order: `host` and `domain` are itself and the domain
the request came to (a statement for host A is refused by host B, whoever
relays it); it has not expired and lasts at most one hour; the signature
verifies under the key derived from the account's **key roots read from the
chain at this node's head block, now** (`roots_version` and `block` say which);
and `host_nonce` is one this node issued, unexpired, **which it deletes in the
same step** (a statement seen twice is refused the second time).

**When the host cannot answer** it says 503 with a header `X-Files-State`
(readable by a page: it is in `Access-Control-Expose-Headers`) and
`Retry-After: 10`. The words are `xfiles_wire::state`:

| `X-Files-State` | when | what the Files app says |
|---|---|---|
| `catching-up` | the node's head block is more than `MAX_LAG_MS` (60 s) older than the node's own clock: it cannot vouch for what the chain says now | "This host is catching up with the network. Try again shortly." |
| `not-set-up` | the node's owner has not said which host account it is | "This host is not set up yet." |
| `no-chain` | the node has no chain | the same |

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
| `GET /block/<cid>` | → the bytes, if this account stored it here; else 404. (The node sends the file itself.) |
| `POST /delete/<cid>` | → 200, or 404. The file goes when no account keeps it. |
| `GET /blocks[?after=<cid>]` | → `BlockList { blocks: [{ cid, size }], more }`, 1,000 at a time. |
| `GET /root` | → the stored `RootAck`, or 404. |
| `POST /root` | `RootUpdate { root, signature }` → `RootAck`; 409 if it is not the next. |
| `GET /stats` | → `Stats { account, app, bytes, blocks, files, root, storage_price, net_price, cpu_price, credit_limit, period, bytes_in, bytes_out, requests, byte_ms, block, quota }`. Prices are the host's row on chain; `storage_price` is per GB for thirty days. |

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

The node's administrator, as the node's other admin doors decide it
(`x-admin`'s `checkAuth`): **by the socket the request arrives on, not by the
name it asks for**.

- A node administered by passkey (one started with an enrol password, or
  with a passkey enrolled: every node that listens on TCP as the scripts here
  start them): the node's own UNIX socket, or the admin sign-in. Loopback TCP
  is **not** the administrator. Seen on the scratch node: `GET /config` over
  TCP from the same machine answers 401, over the socket 200.
- A node with neither: loopback TCP and the addresses of `PSIBASE_ADMIN_IP`
  too, when no `Forwarded` / `X-Forwarded-For` names another address. There,
  **any program on the machine that reaches the node's port can say which
  account the node is.** Accepted for v1 and to be known.

Whoever configures it cannot read the node's key (no door returns the
secret), and naming another account gains nothing without that account's
`setKey` on chain; it can stop the host from being verified.

### The node's owner

`POST /config {"account": "<host account>", "quota": <bytes per account and
app, optional; 1 GiB if never set>}` → `{account, key, quota}`; `GET /config`
the same. The first `POST` makes the node's key (random, made on the node,
never leaves it; it is the node's key, no person's). The owner then publishes
it: `hosts.setKey(key)`.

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

It calls one service: `x-admin.checkAuth`, for `/config`. It sends no
transaction and writes nothing to the chain.

**Node-local rows (subjective database, this service's own):** its config
(host account, quota, the node's secret key), unspent nonces, open sessions
(token hash, account, app, expiry), which blocks each account and app pins,
each stored block's size and pin count, each account and app's usage, and its
last root with both signatures.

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
- "Public" for a file at a host means stored unsealed: the host can read it.
  It is still served only to its owner in v1 (no public door).

Two copies of a file are known to be the same by the content id of the plain
bytes, which the client computes and checks after every copy; a host cannot
compute it for a sealed file and is not asked to.

## Who may call a host (CORS and the page's policy)

`x-files` answers `Access-Control-Allow-Origin: *`, methods `GET, POST,
OPTIONS`, headers `Authorization, Content-Type`. That is safe **for the
host**: nothing is answered on the strength of anything a browser adds by
itself (no cookie; the token is held only by the account's client), so a
page that can read an answer learns nothing it could not ask for directly.

What keeps **a page** from contacting a host is not the host:

- a host under the network's own root (`x-files.<root>` and any registered
  host domain that ends in `.<root>`): the Files page asks it directly. Its
  site policy needs `connect-src 'self' *.{{root}}` (written out in
  `Hosts/DESIGN.md`, "Proposals"); the page's one request seam sends only to
  a name that `hosts` lists **and** that passed the two checks above;
- any other domain: the page has no policy that reaches it. The request goes
  to the dock (Home), which makes it only for a domain the person approved
  for that app, on a sheet Home draws.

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

## Not built

Charging; a public door; several keys per host; several nodes of one host
sharing a store; removal of an account's data after it stops paying;
garbage collection of blocks no root reaches (the client deletes what it
replaces).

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
3. On each node, `POST /config` (through the socket) names the account, the
   domain and the host key's secret. `GET /whoami` then answers.
4. The walk without a browser:
   `packages/user/Ipfs/ui/src/stores/walk.live.test.ts`, run with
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

What that walk does not show: a real domain with a certificate, a browser,
two machines. A registered domain carries no port, so on a development
network the outside host's port is given beside it; on a real network every
host is at `https://x-files.<domain>` and nothing else is asked.
