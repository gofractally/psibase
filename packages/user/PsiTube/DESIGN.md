# PsiTube: video as HLS in our store, shared between viewers

Status words used below. BUILT: it is in this tree and a test or the proof
runs it. PROPOSED: a design, nothing of it is built. ASK: it needs another
builder's area; nothing here edits that area. UNVERIFIED: stated from
memory or from a package's own text, not measured here.

Before this document there was no PsiTube package in any worktree: only the
mock (`social/mocks/psitube.html`) and the notes in `REVISIT.md`.

The owner's words that bind this design:

- "can we use our IPFS store as the base file and get the meta data to use
  it like PeerTube.. hosted from PsiTube ?"
- "Yes, lets integrate that library, and if we can do the transcoding in
  the browser that would be great. A user opts in to peer sharing to save
  their own bandwidth costs and if they turn it off they pay to download
  from the server themselves."

So peer sharing is the viewer's own setting and it is OFF until the person
turns it on. Off: the player reads only from the host, and whoever the
file's read level says pays the host for those bytes. On: peers first, the
host as the fallback; the host does not bill bytes that came from a peer
because it never sent them.

What is in `proof/` beside this file is a proof on one machine with
stand-ins (section 9). Everything else is PROPOSED.

## 0. Facts this design stands on (read from the tree, not assumed)

From `packages/local/XFiles/XFILES.md` at 9723519def:

- A host stores BLOCKS of at most 1 MiB, each under its content id.
  Through the envelope door a block is at most 1 MiB less the envelope:
  "keep blocks to 1,040,000 bytes".
- `GET /v1/read/<account>/<app>/<content id>` answers a raw id with that
  block, whole or by `Range`. For a FILE's id (a top block over parts) a
  ranged read is answered only "as far as the block they begin in goes",
  and a file of several blocks asked with no `Range` is refused (400).
- A file's parts are chunks of EXACTLY 1 MiB (profile `unixfs-v1-2025`,
  `common-lib/src/cid.ts`); a raw block's id is `sha256` of its bytes.
- Read levels: 1 PUBLIC (the owner pays, `public_out`), 2 SIGNED_IN (the
  reader pays, `bytes_out`), 3 LIST (listed readers, in the file's app; the
  reader pays). Every block starts at level 3 with an empty list. A level
  is set per block by the owner's signed `Permit` (at most 1,000 ids an
  order), and only for LIVE blocks (blocks a root names).
- The live set: a block is kept only while a signed root order names it;
  one order adopts or releases at most 2,048 ids; a larger change is
  several root orders, each a valid root.
- NO APP PAGE CONNECTS TO A HOST. A page's bytes go page -> its plugin ->
  supervisor -> `/outside.html`, one exchange of at most 1 MiB, to a host
  on the person's list for that app. No app's policy names a host.
- A plain `<video src>` of a file that is not public would need the
  reserved `ticket`, which is an OPEN owner question and not built.
- The host may run a relay (STUN/TURN, its own process). `GET /v1/ice`
  gives a signed-in account credentials for it; what the relay carries is
  billed as `relay_bytes` at the same price as any other byte.
- The node gives node-local services websockets (`XIntro` uses them, with
  a 30 second single-use ticket because a socket carries no header).

From the library's own source (p2p-media-loader-core 5.0.0, read in a
scratch directory before anything was wired):

- `validateP2PSegment(url, byteRange, data) => Promise<boolean>` exists
  (`src/types.ts`). It is called for every download that holds a peer's
  bytes, whichever source finished it; a failure closes the connection to
  that peer and the segment is fetched again. Bytes that came only over
  HTTP are not validated by the library ("HTTP is trusted").
- ITS DEFAULTS REACH OUTSIDE: `announceTrackers` defaults to three public
  trackers and `rtcConfig` to Google's and Twilio's STUN servers
  (`src/core-config.ts`). An integrator that passes neither key uses them.
- Its HTTP side is `window.fetch(new Request(url))`; the only hook is
  `httpRequestSetup`, which returns a `Request`. A download a peer began
  may be finished over HTTP with `Range: bytes=<loaded>-`.
- Its tracker client is its own code in the core (no `bittorrent-tracker`
  dependency): JSON text frames on a `WebSocket`, the WebTorrent announce
  shape (`action`, `info_hash`, `peer_id`, `numwant`, `offers`, `offer_id`,
  `to_peer_id`, `answer`). There is no hook for another carrier.
- `isP2PDisabled: true` turns all peer functions off for a stream;
  `swarmId` names the swarm (default: the manifest's URL).

## 1. Storage shape

### 1.1 The decision: one segment is one block

A video is stored as

- one INIT block (the fMP4 `ftyp`+`moov`: codecs, sizes, no media);
- N SEGMENT blocks, each one fMP4 fragment (`moof`+`mdat`) that starts
  with a key frame, EACH AT MOST 1,040,000 BYTES;
- one MANIFEST block: a pssz record naming them (1.3).

Each is a RAW block. Its content id is `sha256` of exactly the bytes a
viewer receives, from the host or from a peer.

Why not one fMP4 file per rendition addressed by byte ranges
(`EXT-X-BYTERANGE`), which is the usual shape:

1. Our files are cut at exactly 1 MiB, and segments end where key frames
   fall. A segment would straddle a part boundary almost always. The read
   door answers a range only to the end of the block it begins in, so one
   segment would take two requests and the library, which expects the
   range it asked for, treats the short answer as an error
   (`http-bytes-mismatch`).
2. A piece that crosses two parts has no content id of its own. Checking a
   peer's bytes would need both parts whole, or a second table of segment
   hashes beside the ids the store already has.
3. With one segment one block, THE STORE'S ID IS THE SEGMENT'S CHECK.
   Nothing is hashed twice, no second index exists, a copy of the video at
   another host is the same ids ("a copy is a pin" works per block), and a
   segment travels page -> plugin -> host in exactly one exchange.

What it costs:

- A SEGMENT CANNOT EXCEED 1,040,000 BYTES. The segmenter closes a segment
  at the last key frame that fits and forces a key frame when the bound is
  near; HLS allows segments of unequal length (`EXTINF` per segment). At a
  2 second segment that is an average of about 4 Mbit/s, at 4 seconds
  about 2 Mbit/s; a rendition with a higher rate gets shorter segments.
  An uploader's source that cannot be cut that way (a single key frame
  larger than the bound) is refused at upload with that reason.
- One read level PER BLOCK: publishing a video is one `Permit` for each
  1,000 blocks (an hour at 4 seconds a segment is 900 blocks: one order).
- More blocks than a 1 MiB cut would give (a 2 Mbit/s hour: about 900
  blocks where a plain file has 860). Storage is charged by bytes, so this
  costs requests, not money.

ASK (alternative, section 8, H3): if the read door took a top block whose
parts have UNEQUAL sizes (the dag-pb block already carries each part's
size), a video could also be ONE file whose parts are the segments: one
id to permit, to copy, and to mirror. It is not needed for this design and
changes what "the content id of a file's bytes" means, so it is only named.

### 1.2 What the playlist names

The stored thing is NOT an `.m3u8`. It is the manifest record (1.3), and
THE PAGE BUILDS THE HLS PLAYLIST TEXT ITSELF, in memory, from that record,
and hands it to hls.js as a `blob:` address. Reasons: every psibase app
record is pssz/pjson; a playlist stored as text would carry addresses, and
an address names a host, which changes when a video is mirrored; and what
the page builds it can trust (no injected tags, no address of another
origin).

In the playlist each segment's address is

    https://<the PsiTube page's own origin>/_block/<content id>

It is not a real address at any server. It is the name by which the page's
own code is asked for that block (section 3.2) and the name peers use for
it among themselves. The content id is the last path element, so the
validation hook reads the expected hash from the `url` it is handed.

### 1.3 The manifest record (PROPOSED; the proof uses the same members as JSON, a stand-in)

    VideoManifest {
        version: u8,                 // 1
        renditions: [Rendition],     // one in v1
    }
    Rendition {
        codecs: String,              // "avc1.64001f,mp4a.40.2"
        width: u16, height: u16,
        bandwidth: u32,              // peak bits per second
        init: Cid,                   // 36 bytes
        segments: [Segment],
    }
    Segment { cid: Cid, bytes: u32, duration_ms: u32 }

At 44 bytes a segment one manifest block holds about 23,000 segments, a
day of video at 4 seconds each. The manifest's own content id is what
PsiTube's record keeps: from it everything else is checked (the manifest
against its id, the init and every segment against the ids in it).

### 1.4 How a peer's segment is verified before it is played

BUILT (`proof/lib/verify.mjs`, used by the proof's pages):
`validateP2PSegment` takes the content id from the address, requires it to
be a raw sha2-256 id, hashes the bytes with `crypto.subtle` and compares
all 32 bytes. False closes that peer and the library fetches the segment
again (from another peer or the host). The proof shows both: a true
segment from a peer accepted, and a peer made to send wrong bytes refused.

Bytes from the host are checked too, by our own code (the plugin checks a
block against its id before answering: `get_part` already says "checked
against its id"). So nothing reaches the player unchecked from either
source.

### 1.5 One rendition first; what several bitrates add

v1 stores ONE rendition. Several add: a multivariant playlist built by the
page (one `EXT-X-STREAM-INF` per rendition, each its own media playlist
blob); the upload encodes N times (N times the upload time on the
uploader's device); storage about the sum of the bitrates; the key frames
of all renditions must fall at the same times so hls.js can switch at a
segment boundary; and the swarm of one video splits by rendition, so each
rendition's viewers share only among themselves. The record already holds
a list. Audio in its own rendition (the library's "secondary stream") is
not planned: audio stays muxed in the segment.

## 2. PsiTube's own record

PROPOSED: the `psitube` service's table, queried with pql.

    Video {
        id: u64,                    // the service's counter
        owner: AccountNumber,       // the channel
        title: String,              // at most 200 bytes
        description: Cid?,          // a Markdown block at the host, or none
        thumbnail: Cid,             // a raw block at the host (see below)
        manifest: Cid,              // the VideoManifest block
        hosts: [String],            // domains of hosts that keep it, first is the uploader's; at most 4
        duration_ms: u32,
        width: u16, height: u16,
        bytes: u64,                 // sum of the rendition's blocks
        read: u8,                   // 1 public, 2 signed-in, 3 listed: what the owner SET at the host
        sealed: bool,               // section 6; false in v1
        published_ms: u64,
    }

Indexes: by id; by (owner, published). The thumbnail is a block at the
host and not bytes on chain (the flag in REVISIT.md: a thumbnail on chain
is content on every node); a feed shows a letter tile until it arrives.
`read` in the record is a statement for the page (what to say before
playing, who will pay); the host's own row is what decides.

FEWEST ROUND TRIPS TO START PLAYING: one pql query answers the whole
record; then, at the host, (1) the manifest block, (2) the init block and
(3) the first segment. Opening a session at a host the viewer has not used
in the last hour is two more (`/challenge`, `/session`); a public video
needs none. The feed's query already returns `manifest` and `hosts` for
each row, so opening a video from the feed needs no chain query at all.
PROPOSED later, not v1: the first segment's id and the init's id in the
record, which lets (1), (2) and (3) go at once.

## 3. The player

### 3.1 The parts

hls.js 1.7.5 plays through Media Source Extensions: our code hands it
bytes; no `<video src>` points at a host. p2p-media-loader-hlsjs 5.0.0
replaces hls.js's fragment loader; its core decides, segment by segment,
peer or HTTP. Safari on iPhone has Managed Media Source from iOS 17.1 (the
library's README names that version; UNVERIFIED here).

ONE FUNCTION BUILDS THE LIBRARY'S CONFIGURATION (BUILT for the proof:
`proof/lib/p2p-config.mjs`), and nothing else constructs the engine:

- `announceTrackers`: exactly the one tracker address the caller gives;
- `rtcConfig.iceServers`: exactly what the caller gives, `[]` by default;
- `swarmId`: the manifest's content id;
- `validateP2PSegment`: 1.4;
- `isP2PDisabled`: true unless the person's setting is on.

A test asserts that the merged configuration the library reports
(`getConfig()`) names no address but the ones passed in, for both streams,
so a default that reaches outside cannot survive a careless edit. SECOND
GUARD, ASK (section 8, P1): the PsiTube page's `connect-src` names no
outside host, so a later version of the library that adds a default
cannot reach it either: a websocket is refused by the policy. (A browser's
policy does not stop STUN: `iceServers` has no policy directive in any
browser today. For that the one function and its test are the guard.)

### 3.2 Where "HTTP" goes: the plugin, not the network (ASK P2)

In the real page the library's HTTP download of
`https://<own origin>/_block/<cid>` must not reach any server. PROPOSED:
the page answers it from its plugin:

    page: fetch for /_block/<cid> (with or without Range)
      -> psitube plugin `block(video, cid)` -> the plugin's Rust store
      -> supervisor -> /outside.html -> POST /v1/as { GET /read/<owner>/psitube/<cid> }
      <- bytes, checked against the id by the plugin
    page: Response(200, or 206 with Content-Range for a Range)

How the fetch is caught, two ways, to be chosen with the supervisor's
builder: (a) the PsiTube page wraps `window.fetch` for that one path
prefix and passes everything else through untouched (about 30 lines, no
new platform piece; the library has no hook, so this is a shim around it);
(b) a service worker of the PsiTube origin that asks the open page. (a) is
my lean. Longer term: propose to the library an option for the HTTP
function, and drop the shim.

THIS IS WHY NO READER TICKET IS NEEDED, at any read level. The ticket
exists for a `src` that cannot carry a session. Here no `src` reaches a
host: hls.js feeds Media Source from bytes the page's plugin fetched with
the reader's own session (or with none, for a public file). The open
question on the ticket can stay open as far as PsiTube is concerned.

Cost, UNVERIFIED: each segment crosses page, supervisor and plugin (up to
1 MiB copied at each crossing). XFILES.md says the same of the Files page
and that it is not yet measured. A 2 Mbit/s video needs one such crossing
every 4 seconds, far below the 40 to 50 MiB/s the removed client reached.

### 3.3 Falling back to the host at once

The library's rule (its `urgentBufferThreshold`): a segment the player
needs while less than the threshold is buffered is fetched over HTTP AT
ONCE; segments further ahead wait for peers while the buffer drains. So
the first segments of every play come from the host (start is never slower
than with sharing off), and a swarm that is slow or empty costs nothing
but the wait that the buffer already covers. PROPOSED values: threshold 10
seconds on VOD (the library's default is 15), `p2pNotReceivingBytesTimeoutMs`
2000 (default), `httpDownloadTimeWindow` kept short so the host is asked
only for what is about to play. A peer that stalls mid-segment: the
library finishes the segment from the host with `Range` from the byte it
reached, and the whole is still validated (1.4).

### 3.4 The setting

`peer_sharing: bool`, DEFAULT FALSE, the person's setting for PsiTube,
kept where app settings are kept (`files.<network>/@<user>/apps/psitube/…`,
sealed with the app's own key; a device cache only for first paint). A
guest (nobody signed in) has no settings file: for a guest it is off and
cannot be turned on in v1.

EXACTLY WHAT DIFFERS WHEN IT IS OFF: `isP2PDisabled: true`. The library
then opens no tracker socket, creates no `RTCPeerConnection`, sends and
receives nothing to or from any viewer; the page asks no tracker ticket
and no STUN address; every segment is one request to the host through the
plugin. Nobody learns the viewer's address but the host. Turning it off
during play destroys the peers at once (`applyDynamicConfig`).

When it is ON: both directions. The person receives from peers and gives
to peers what they already hold in memory for this video (the library
keeps segments in memory only, bounded; nothing is written to disk and
nothing is given after the page closes). One switch, as the owner said it;
"receive but do not give" (`isP2PUploadDisabled`) exists in the library
and is NOT offered: a swarm of takers gives nothing.

WHAT THE PERSON IS SHOWN. At the switch, once, before it turns on:

> Share video with other viewers
> While you watch, parts of this video come from other people watching
> it, and parts you have are sent to them. What comes from other viewers
> is not charged by the host. Other viewers of the same video can see your
> IP address while you watch, and sharing uses your own connection's
> upload. You can turn this off at any time.

And under the player, always, one line of the real numbers for this play:
"From the host: 12.4 MB (you pay) · From viewers: 30.1 MB (free) · Sent to
viewers: 8.0 MB". For a public video the first part reads "(the channel
pays)". With sharing off it reads "From the host: 42.5 MB (you pay) ·
Sharing with viewers is off". The numbers are the library's own events
(`onChunkDownloaded`, `onChunkUploaded`), the same the proof counts.

## 4. Finding peers

### 4.1 The tracker (PROPOSED; ASK H1; the proof runs a stand-in)

The library needs a WebTorrent-style tracker on a websocket: a peer
announces "I am in swarm X" with some WebRTC offers; the tracker hands
each offer to another peer of X and carries the answer back. After that
the two talk directly and the tracker is out of it.

WHERE: at the host that keeps the video, as a door of the node-local
service (feature `swarm` of x-files, or a small service beside it as
XIntro is beside XHttp). It is the one party that already knows who may
read which block, already has the viewer's session, and already has
websockets. Nothing outside the project is involved.

- `POST /v1/swarm-ticket` with the session (or with nothing for a public
  video): `{ owner, app, manifest }` -> `{ ticket, expires_ms }`. The host
  answers only where the asker MAY READ THE MANIFEST BLOCK TODAY, by the
  same function as the read door, and in the same words when not (so the
  door tells nothing about what an account keeps). The ticket is random,
  kept in a row, good once, for 30 seconds: XIntro's pattern, for XIntro's
  reason (a socket carries no header).
- `GET /v1/swarm?t=<ticket>` upgrades to a websocket. The socket is bound
  to ONE video: every message on it is filed under (owner, app, manifest)
  whatever `info_hash` it states. Someone with a ticket for video X cannot
  reach the peers of video Y by naming Y's hash.
- WHO MAY ANNOUNCE OR GET PEERS: whoever may read the video, and nobody
  else. A reader taken off a list gets no new ticket; open sockets end at
  the session's end (at most an hour).

WHAT THE TRACKER LEARNS: which accounts are watching which video now, and
each socket's IP address (it has both already from the read door); the
offers and answers it passes, which contain the peers' candidate
addresses. It learns nothing of which segments move between peers, and it
sees no media. WHAT A PEER LEARNS: the IP address of each peer it connects
to, and that that address is watching this video. It does not learn the
account: the peer id is random for each play.

WHAT IT COSTS THE HOST: one socket a viewer who has sharing on, and one
small JSON exchange for each announce (the library's default interval is
the tracker's to state; PROPOSED 60 seconds) and for each offer passed.
PROPOSED billing: each ticket and each announce counts as a `request` of
the announcing account (of the video's owner, for a guest of a public
video); no bytes. Sharing saves the host bandwidth it would have sold, so
a host may also choose not to run the door: `/whoami` says the feature,
and a host without it is a host (the setting then reads "This host does
not offer sharing between viewers").

ABUSE BOUNDS, PROPOSED: at most 4 swarm sockets an account (8 an IP
address for guests); a message at most 16 KB (an announce with 5 offers is
about 6 KB); at most 10 offers an announce; a rate allowance per socket as
XIntro's (burst 20, 2 a second); at most 2,000 peers a swarm kept in
memory, the oldest silent ones dropped first; a socket silent for two
announce intervals is closed. Nothing is written to disk but the ticket
row.

THE WIRE FORMAT is the library's (JSON text frames), not pssz: it is the
protocol of a library we do not own, at the one door that speaks to it.
The ticket door is pssz like every other door. Said here because the
project's rule is pssz/pjson for our own data: this is the exception and
its reason.

HARD TO UNDO, FOR THE COORDINATOR (question Q1 in the report): how the
PAGE reaches that socket. The page's policy names no host, and a
websocket cannot be carried through `/outside.html` (one request, one
answer). Three ways: (a) the supervisor gains a second narrow way out, a
socket to a host on the person's list, relayed to the page as messages;
(b) the tracker lives on the NETWORK's own nodes at one fixed name under
the root that the PsiTube policy names (as it names `profiles.{{root}}`),
and takes a "swarm pass" signed by the host's key (`{manifest, reader or
none, expires}`) that the plugin fetched through the normal way out, so
the network's node checks the pass against the host key on chain and
needs to know nothing else; (c) the PsiTube policy names hosts. (c) breaks
the rule and is not proposed. My lean is (b): no new way out of the page,
the right to read is still decided by the host, and a video kept at two
hosts has ONE swarm, not one per host. Its cost: the network's nodes carry
the sockets, so that cost needs a payer (the announcing account's
`requests` on the network, by the usual rule).

### 4.2 Signalling and the limit across networks

Signalling (offers and answers) goes through the tracker above and
nowhere else. For two browsers to connect directly each needs an address
the other can reach:

- ON ONE MACHINE OR ONE LOCAL NETWORK: host candidates are enough;
  `iceServers: []`. This is the proof.
- ACROSS THE INTERNET, each behind a home router: each browser must learn
  its public address from a STUN server, or no pair connects. PROPOSED:
  the STUN service of the host's own relay (`GET /v1/ice` already lists
  it), and ONLY its `stun:` address. A host that runs no relay: sharing
  works only between viewers that can already reach each other (the same
  network, or a public address); otherwise every viewer falls back to the
  host. The setting stays on and the line under the player shows 0 from
  viewers.
- WHERE A RELAY WOULD BE NEEDED (both behind address-translating networks
  that STUN cannot pass, common on mobile networks): THE PAIR DOES NOT
  CONNECT, and the segment comes from the host. The swarm deliberately
  does NOT use the relay's TURN service: relayed bytes are `relay_bytes`
  at the host's network price, the same price as reading from the host,
  and slower. A relayed swarm would cost what it was meant to save.
  UNVERIFIED: what share of real viewer pairs connect with STUN alone;
  PeerTube and the library's authors report "most desktop, fewer mobile";
  we have no measurement.

The project's own relay CHANNEL design (the Relay package) is for
messages between accounts, not for bulk video; it is not used here.

## 5. Billing

WHO PAYS THE HOST FOR A SEGMENT IT SENDS (the read door's rule, unchanged;
PsiTube adds nothing):

| video's level | viewer | pays |
|---|---|---|
| 1 public | anyone, signed in or not (a guest) | the channel (`public_out`) |
| 2 signed-in | any signed-in account | the viewer (`bytes_out`) |
| 3 listed | a listed account, in PsiTube | the viewer (`bytes_out`) |
| 2 or 3 | a guest | nobody: refused (`sign-in`); the page says "Sign in to watch" |

PROPOSED DEFAULT FOR A NEW VIDEO: level 2. That is the owner's sentence
("if they turn it off they pay to download from the server themselves"):
the viewer pays for what the viewer takes from the host. Level 1 is the
channel's choice, made with the standing sentence at that moment: "Anyone
can watch this, and you pay for their views."

BYTES FROM A PEER ARE NOT BILLED BY ANYONE: the host did not send them and
does not see them. The tracker's messages are requests, not bytes (4.1).
A segment a peer began and the host finished is billed for the bytes the
host sent (the `Range` it answered) and no more.

WHEN THE PAYER HAS NOTHING LEFT the read door answers 429
`over-allowance`. For a viewer who pays: the page asks to fund the host
(the standing rule: an app asks for more, never shows the raw refusal);
segments from peers still play meanwhile. For a public video whose channel
has nothing left: the host serves nobody, AND THE SWARM STILL CAN: viewers
with sharing on keep playing what peers hold. (The manifest and init must
have been fetched before; a new viewer who cannot get the manifest from
the host cannot start. PROPOSED later: peers also serve the manifest and
init, checked against their ids like any block.)

WHAT A POPULAR VIDEO COSTS. Take a 100 MB video, 1,000 views, a host price
of P per GB, and `f` the share of bytes that came from peers:

- PUBLIC, no sharing: the channel pays 100 GB × P.
- PUBLIC, viewers sharing: the channel pays (1 − f) × 100 GB × P. The
  first seconds of every play come from the host (3.3), so f is below 1
  even in a full swarm; the library's authors speak of 50 to 90 percent
  for popular content (UNVERIFIED; the proof's two-viewer figure is in the
  report and is not a forecast).
- SIGNED-IN (the default): the channel pays nothing for views, only its
  storage. Each viewer pays 100 MB × P with sharing off, and
  (1 − f) × 100 MB × P with it on. THE SAVING IS THE VIEWER'S OWN, which
  is exactly why the setting is the viewer's.

A video nobody else is watching has f = 0 whatever the setting.

WHAT SHARING COSTS THE PERSON WHO SHARES: their own connection's upload,
which the host does not bill and the page shows ("Sent to viewers"). On a
metered connection that is real money to somebody else; the sentence at
the switch says "uses your own connection's upload".

## 6. Sealed (encrypted) videos (PROPOSED; not v1)

In v1 a file anybody but its owner reads is NOT sealed (XFILES.md: the
feature `sealed-readers` is reserved). A video at any level is therefore
readable by the host that keeps it, and the page says so when a video is
shared ("not encrypted; the host could read it"), as every page must.

When `sealed-readers` exists: each segment is sealed as a file's part is
(AES-256-GCM under the video's content key, the nonce the segment's
number), and THE BLOCK IS THE CIPHERTEXT. Its content id is the hash of
the ciphertext. Then:

1. PEERS SWAP CIPHERTEXT. A peer holds and gives exactly what the host
   holds. The swarm needs no key and learns no plain byte.
2. THE CONTENT-ID CHECK IS ON THE CIPHERTEXT, first, in
   `validateP2PSegment`, exactly as for a plain video. A wrong block is
   refused before any key touches it.
3. DECRYPTION IS AFTER THE CHECK AND BEFORE THE PLAYER: a thin wrapper
   around the engine's fragment loader opens the block and hands hls.js
   the plain fragment. GCM then proves a second thing the id cannot: that
   this block is segment number n of THIS video (the nonce), so a true
   block of the same video cannot be played in another's place.
4. The content key reaches a listed reader boxed to the reader's own key
   (`seal_keys`), never through the swarm and never through the tracker.
5. The library keeps what it downloaded (ciphertext) for other peers; the
   plain bytes live only in hls.js's buffers.

A segment is then at most 1,040,000 − 16 bytes. HLS's own AES-128
(`EXT-X-KEY`, which hls.js decrypts itself) is NOT used: it is CBC with no
integrity, and a second sealing format beside the store's.

## 7. Upload

### 7.1 In the browser: can it be done

YES in Chromium, PROBABLY in current Safari and Firefox, with WebCodecs;
NOT RECOMMENDED with ffmpeg in WebAssembly. Nothing below was fetched or
run: the candidates are named for approval (question Q2).

WHAT IS NEEDED: (1) read the person's file: demux MP4/MOV/WebM into
encoded samples; (2) decode (`VideoDecoder`, `AudioDecoder`); (3) scale to
the rendition (a canvas or `VideoFrame` resize); (4) encode H.264
(`VideoEncoder`, key frames where WE ask: this is what lets the segmenter
hold the 1,040,000 byte bound) and AAC (`AudioEncoder`); (5) mux fMP4
fragments; (6) hash and store each as it is made.

WebCodecs, FROM MEMORY, UNVERIFIED HERE (no network research was done, and
the two approved packages say nothing of it): Chromium has all four
classes since version 94, H.264 and AAC encoding through the platform's
encoders. Safari has `VideoEncoder`/`VideoDecoder` since 16.4 and the
audio classes since 26. Firefox has WebCodecs on desktop since 130;
whether it encodes H.264 and AAC on every platform, and Firefox for
Android at all, I do not know. The page must ask
`VideoEncoder.isConfigSupported` and `AudioEncoder.isConfigSupported` and
say plainly where it cannot ("This browser cannot prepare video. Use
<list>, or upload a file already prepared."). A proof in headless Chromium
is the next step once a muxer is approved; Safari and Firefox need a walk
in Playwright's WebKit and Firefox builds, which are on this machine.

CANDIDATES (sizes and licences FROM MEMORY; to be confirmed from the
registry before any fetch, as was done for the player):

| | what it does | licence | size | needs |
|---|---|---|---|---|
| A. `mp4box` (GPAC's mp4box.js) + `mp4-muxer` | demux MP4/MOV; mux fMP4 fragments | BSD-3-Clause; MIT | about 150 KB + 15 KB minified | WebCodecs. WebM input not covered |
| B. `mediabunny` | demux MP4/MOV/WebM/MKV, mux fMP4, drives WebCodecs, has a conversion helper | MPL-2.0 (file-level copyleft: our code stays ours, changes to ITS files must be published) | about 70 KB used parts | WebCodecs |
| C. `@ffmpeg/ffmpeg` + `@ffmpeg/core` | everything, in software | wrapper MIT; the core is GPL (it carries x264) | about 31 MB of WebAssembly | `SharedArrayBuffer` for threads, so the page must be cross-origin isolated (COOP/COEP), which conflicts with a page framed by the dock; single-threaded it encodes well below real time |
| D. our own fMP4 fragment writer + A's demuxer | mux only: `ftyp`/`moov`, `moof`/`mdat` | ours | about 400 lines | WebCodecs; we own the bugs |

RECOMMENDED: A. Both parts are permissive, small, do one thing, and the
encoder is the browser's own (hardware where there is one). B is the more
complete single library and I would choose it if MPL-2.0 is acceptable to
the owner; that is his to say. C is refused: a GPL core, 31 MB, and an
isolation requirement the dock cannot give. The muxer's output is
untrusted until checked: the page parses what it made (box sizes, one
`moof`+`mdat`, begins with a key frame) before storing.

FALLBACK THAT ALWAYS EXISTS: a file prepared elsewhere. A terminal command
in `clpsi` (the app's CLI view) that takes an already-cut directory and
uploads it; the proof's fixture is made exactly that way.

### 7.2 Segmenting, storing, progress, bounds

- THE SEGMENTER closes a segment when the next group of pictures would
  pass 1,040,000 bytes or 4 seconds, whichever is first, and asks the
  encoder for a key frame there. Pure code, BUILT for the playlist side
  (`proof/lib/manifest.mjs` refuses a manifest with a segment over the
  bound); the cutter itself is PROPOSED.
- STORING goes through the PsiTube plugin's Rust store (the one path;
  there is no TypeScript client of a host): for each segment `put_part`,
  one exchange. Every block is STORED at once and free after the host's
  window unless adopted, so ROOT ORDERS GO AS THE UPLOAD GOES: every 1,000
  segments, and at the end, one root order adopts what was stored and the
  app's list names the video as "being uploaded" with the segments so far
  (the live set's own pattern for a large file). The last order adds the
  manifest and marks it whole. A device that stops in the middle leaves a
  partial video the person sees and can resume or remove; nothing is left
  that no root names.
- RESUME: `GET /blocks` says what the host has; the encoder is
  deterministic only per device and run, so resume restarts encoding at
  the first segment the host lacks, from the key frame before it (the
  segments already adopted are kept by id). UNVERIFIED that every
  platform encoder can restart mid-file without a visible seam.
- THEN, IN THIS ORDER: the `Permit`(s) that set the read level (one for
  each 1,000 blocks), and only then the chain transaction that writes the
  `Video` record. THE ONE TRANSACTION THE PERSON MAKES IS "PUBLISH"; no
  other signing by the account's own key is asked. Root orders, permits
  and sessions are signed by the account's key IN THE APP (`app_sign`), as
  every use of a host is, with no prompt.
- PROGRESS is real counts: "Preparing 312 of about 900 segments · Stored
  298 · 41.2 MB at <host>", then "Publishing". Cancel stops the encoder
  and sends nothing; what was stored and not adopted goes after the host's
  window.
- SIZE BOUNDS. The 2,048-parts refusal is for ONE FILE written in one
  call. A video here is NOT one file: it is a list of blocks adopted in
  several root orders, so the 2 GB bound does not apply to it as such. Its
  own bounds: the manifest block (about 23,000 segments, 1.3), the
  account's quota at the host (507 is turned into "ask for more room"),
  and the app's list block if it names every segment (PROPOSED: the list
  names the manifest and the manifest names the segments, so `named`
  follows one level down; ASK H4). v1 limit, chosen and a setting of the
  service: 4 hours or 4 GB a video, whichever is first.

## 8. Asks of other builders (nothing here edits their areas)

HOST (x-files):

- H1. The swarm door: `POST /v1/swarm-ticket` and the websocket, or (Q1,
  way b) a signed swarm pass: `POST /v1/swarm-pass { owner, app, manifest }`
  -> the host key's signature over `{manifest, reader, expires_ms}`, given
  only to who may read the manifest.
- H2. Confirm that a raw block read through `/read` with `Range:
  bytes=<n>-` (open end) is answered 206 to the block's end. The library
  resumes a peer's partial download that way.
- H3. (Alternative only.) A file's top block with parts of unequal size.
- H4. `named`: a block that a named manifest lists counts as named, or
  PsiTube's list names every segment itself (works today; costs list
  room). Which does the library's builder prefer?
- H5. `GET /v1/ice` to a signed-in account that only wants STUN: answer
  the `stun:` address without minting a TURN credential (no `too-often`
  count for it).
- H6. A read level for MANY blocks in one order is capped at 1,000 ids:
  fine. Confirm several orders in a row at one root sequence are taken
  (each has a later `time_ms`).

SUPERVISOR / PLATFORM:

- P1. PsiTube's site policy: `connect-src 'self'` plus at most the one
  tracker name of Q1(b); no host, no outside name. (The second guard on
  the library's defaults.)
- P2. Bytes of one block from the plugin to the page per call (exists as
  the Files page proposal's `get_part`); and, for 3.2(b) only, nothing
  more. Wanted soon after: a part handed over by reference, not copied.
- P3. Q1(a) only: a socket way out. Not asked unless (a) is chosen.
- P4. WebRTC in a framed app page: confirm the dock's frame policy does
  not forbid `RTCPeerConnection` (no `Permissions-Policy` is needed for
  data channels in Chromium; UNVERIFIED in Safari inside a cross-origin
  frame).

HOME / DOCK:

- D1. Settings (full frame) lists PsiTube's "Share video with other
  viewers" with the same sentence, since it discloses the person's IP
  address to other people. The value lives in PsiTube's settings file; if
  Home cannot read another app's sealed file, PsiTube answers it over the
  app's own channel.
- D2. Nothing in the dock bar: the cost line is under the player, in the
  app. The fuel bar already pulses per transaction, and a view is not one.
- D3. "Fund this host" from an `over-allowance` during play: the standing
  ask-for-more flow, opened by PsiTube's request.

NETWORK NODE (Q1(b) only): a node-local tracker service that checks a
host-signed pass against the host key on chain.

## 9. The proof (BUILT: `proof/`; what stands in for what)

Run: `node proof/run.mjs` (needs a Chromium that plays H.264; it uses the
"Chrome for Testing" build already in Playwright's cache, headless, with a
throwaway profile, and refuses every address that is not 127.0.0.1).

| in the design | in the proof |
|---|---|
| the host's read door, through the plugin | a static server on 127.0.0.1 that answers `/block/<cid>` whole or by `Range`, and logs each request with the page that made it |
| the swarm door at the host | a tracker of about 150 lines on 127.0.0.1 (`proof/tracker.mjs`): the announce, offer and answer messages only, no ticket, no check of who may read |
| upload and in-browser transcoding | a clip made by the ffmpeg already on this machine (a test pattern and a tone; no outside file), cut into fMP4 by ffmpeg, then `proof/cut.mjs` names each piece by its content id and writes the manifest |
| the manifest as pssz | the same members as JSON |
| PsiTube's record, the chain, sessions, billing | none. Bytes are counted, nothing is billed |
| STUN from the host's relay | none; host candidates on one machine |
| the setting in the person's sealed settings file | a query parameter of the test page |

What is real in it: hls.js and p2p-media-loader as published, unmodified;
the one configuration function; the content-id check on every block from
either source; the playlist built in the page from the manifest; WebRTC
data channels between separate browser contexts.
