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

NOT PROVEN: THE ROOT BUILD'S REGISTRATION. `CMakeLists.txt` names PsiTube
(client plugin, terminal view, `PsiTube.psi`) and `XSwarm.psi`, and those
targets were never configured or run here (the root build's pinned
sources are not on this machine and nothing is fetched for it). Every
package was built and tested with cargo and `cargo-psibase` instead. The
registration is proven when PsiTube is a landing candidate and the
landing tree builds it.

## The four rules (RULED 2026-12-13 by the coordinator with the platform's builder)

These bind every section below. Each says where the proof shows it, or
that it is not yet shown.

R1. EVERY BYTE FROM A PEER IS CHECKED BEFORE USE. What a peer sent is
hashed and compared with the content id from the manifest, which came by
the trusted path (the manifest block is itself checked against the id in
PsiTube's record on chain), before it reaches Media Source. A mismatch
drops that peer. SHOWN: `proof/run.mjs` step 3, a peer holding three
segments with one changed byte each: the check refused the first one it
sent, the library closed the peer (`validation-failed`), all three
reached the player from the host with the right bytes, playback went on.
Unit tests: `proof/test/verify.test.mjs`.

R2. THE PASS. The tracker admits a socket only on a pass SIGNED BY THE
HOST that keeps the video: short-lived (30 seconds to be used), naming the
manifest id, the viewer's ACCOUNT (no anonymous socket: a guest cannot
share), and who is charged for the tracker's work (the viewer, on the
subjective side, at the node that runs the tracker). One pass is one
socket. The tracker carries announce, offer and answer, filed under the
manifest id, AND NEVER MEDIA. SHOWN with stand-ins (`proof/tracker.mjs`,
`proof/lib/pass.mjs`; run step 0: no pass, another key's pass and a pass
used twice are refused; tests for the expiry, the account, a forged body,
that an offer never reaches another video's peers, that a socket cannot
speak as another peer). SINCE BUILT AND SHOWN (4.1 "as built", 10): the
host's real key and the check against the chain, the pass as pssz, and a
socket that closes (the page asks for a new pass and joins again). NOT
YET SHOWN: the charge.

R3. PRIVACY AT THE OPT-IN, in plain words, and OFF by default. The words:
"others watching this video can see your network address while you share;
the network's tracker sees which video you watch". With it off the page
opens NO tracker socket and NO peer connection at all. SHOWN: run step 2,
page C: zero `WebSocket` and zero `RTCPeerConnection` constructed (counted
by a wrapper installed before any page code), no pass asked, no ICE
candidate. FOUND BY THAT TEST: merely IMPORTING the library constructs one
`RTCPeerConnection` (a probe of the browser at module load,
`webtorrent-client/webrtc-utils.ts`; it gathers no candidates and sends
nothing). So with sharing off THE LIBRARY IS NOT LOADED: the page plays
with plain hls.js and its own small fragment loader (3.1). The words on
the screen and the setting's storage are NOT BUILT.

R4. THE PAGE'S POLICY AND THE LIBRARY'S DEFAULTS. `connect-src` names the
tracker's one host and nothing else new. The library's default public
trackers and Google/Twilio STUN are overridden in ONE place
(`proof/lib/p2p-config.mjs`), with a test on the configuration the library
itself reports after merging its defaults
(`proof/test/p2p-config.test.mjs`: it first shows that the library's bare
defaults DO name those five addresses, and that leaving either key out
still reaches them). STUN only from the network's own relay; NO TURN
relaying of video: a pair that cannot connect directly falls back to the
host (the function refuses a `turn:` address). SHOWN: the test; and in the
run, every request and socket of every page was to 127.0.0.1 (anything
else is refused by the browser's resolver and by a rule on each request,
and would be listed: none was), and no peer connection was given any ICE
server. NOT YET SHOWN: the real page's policy (there is no real page), and
STUN at all (the proof is one machine).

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
- Read levels: 1 PUBLIC, 2 SIGNED_IN, 3 LIST (listed readers, in the
  file's app). WHO PAYS FOR A READ (`wire::read::pays(level, session)`):
  the reader when the request carries a session, at every level
  (`bytes_out`); the owner only for a public file read with no session
  (`public_out`). Every block starts at level 3 with an empty list. A level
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

### 1.3 The manifest record (BUILT: `core/`; pssz, and the proof plays from that same code)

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

As psio packs it a segment is 49 bytes (44 of fields), so one manifest
block holds about 21,200 segments: 23 and a half hours of video at 4
seconds each (BUILT and measured: `core/src/tests.rs`). The manifest's own content id is what
PsiTube's record keeps: from it everything else is checked (the manifest
against its id, the init and every segment against the ids in it).

ONE CODE reads and writes it: the crate `psitube-core` (`pack`, `open`,
`faults`, `named`, `names`, `playlist`). The client plugin links it; the
proof loads the same crate built for a browser (`proof/manifest`, 57 KB)
and has no manifest code of its own in JavaScript. An id in the record is
the 36 bytes themselves (`[u8; 36]`), never text.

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

BUILT: the `psitube` service's table (`service/src/lib.rs`), queried with
pql through `psitube+1` (`query-service/`), with the client plugin
(`client-plugin/`) and the terminal view (`cli-view/`).

    Video {
        id: u64,                    // the service's counter; newer is larger
        owner: AccountNumber,       // the channel
        title: String,              // one line, at most 200 bytes
        manifest: [u8; 36],         // the VideoManifest block
        thumbnail: bytes,           // a raw block's id at the host, or empty (see below)
        description: bytes,         // a Markdown block's id at the host, or empty
        hosts: [AccountNumber],     // the hosts that keep it, by their account in the Hosts registry; 1 to 4, the uploader's first
        duration_ms: u32,
        width: u16, height: u16,
        bytes: u64,                 // sum of the rendition's blocks
        read: u8,                   // 1 public, 2 signed-in, 3 listed: what the owner SET at the host
        published: u32,             // the block's time, seconds
    }

Actions: `publish`, `edit` (title, thumbnail, description, read), `remove`;
the last two by the owner only. Queries: `video(id)`, `channel(owner,
before)`, `latest(before)`, pages of at most 50 from the newest back.

WHERE THE BUILT RECORD DEPARTS FROM THE FIRST PROPOSAL, and why:

- `hosts` are ACCOUNTS, not domains. A domain in a record is an address
  the page would have to trust; an account is looked up in the Hosts
  registry, which also gives the host's key (the swarm pass is checked
  against it, 4.1).
- NO `sealed` MEMBER. Sealed videos are not v1 (section 6); a member that
  is always false is a second convention waiting to be misread. It comes
  with the feature.
- `published` is the block's time in seconds, as the chain states it.
- WHO IS ANSWERED A RECORD (the queries, default deny; D4, RULED
  2026-12-13). Nobody signed in (a guest) is answered the records of
  level 1 videos and nothing else. A level 2 record goes to anyone signed
  in; a level 3 record to its owner only, until the service can see the
  list (it is kept at the host). A request another app's page passed on
  arrives from nobody, so it is a guest's and no more. BUILT and tested.
  A RECORD IS NOT THE VIDEO: whether a guest can PLAY is the host's read
  level for the blocks, and is NOT DECIDED HERE (left as the host has it:
  a level 1 block's reads are charged to its owner).
- The plugin answers ITS OWN PAGE ONLY, reads included (which videos an
  account looks at is not another app's to ask), and reads an answer
  whole or not at all: an answer that is not about what was asked, or
  holds a member that is not what it must be, is an error.

Indexes: by id; by (owner, id). The thumbnail is a block at the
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

- `announceTrackers`: exactly the one tracker address of the swarm's
  entry, with the pass;
- `rtcConfig.iceServers`: exactly the entry's `stun:` addresses, `[]` in
  the proof; a `turn:` address is refused;
- `swarmId`: the manifest's content id;
- `validateP2PSegment`: 1.4;
- `isP2PDisabled`: true unless the person's setting is on.

WHERE PEERS ARE FOUND AND WHAT ADMITS THE VIEWER IS ONE SEAM: one function
of the page, `swarmEntry()`, answers `{ tracker, pass, stun }`. In PsiTube
it asks the plugin, which asks the host for the pass; in the proof it asks
the stand-in host. Nothing else knows a tracker's address.

WITH SHARING OFF THE LIBRARY IS NOT LOADED AT ALL (rule R3: importing it
makes a peer connection). The page then plays with plain hls.js. With
sharing on, the library is imported at that moment (a dynamic import).

ON OR OFF, hls.js's own loader is replaced by one of about 70 lines
(BUILT: `proof/page/block-loader.mjs`): whatever hls.js itself loads under
the block prefix is asked of the one block function below (with sharing
off every fragment; with sharing on the init block, which the library
leaves to hls.js: the first run of the proof showed that block going
around the check, and this closed it). Only the playlist, a `blob:`
address the page made, goes to hls.js's own loader.

### 3.2 Where "HTTP" goes: one function, and a door that serves blocks only (ASK P2)

ONE FUNCTION OF THE PAGE REACHES THE HOST FOR A BLOCK: `block(cid)`. It
answers the bytes of one raw block, already checked against the id, or it
throws. In PsiTube it calls the plugin:

    block(cid)
      -> psitube plugin `block(video, cid)` -> the plugin's Rust store
      -> supervisor -> /outside.html -> POST /v1/as { GET /read/<owner>/psitube/<cid> }
      <- at most 1,040,000 bytes, checked against the id by the plugin

Two callers and no third: hls.js's loader (3.1), and the answer to the
library (sharing on). The library asks for a segment with
`window.fetch` and has no hook for another way, so the page answers ITS
requests for a block's name itself (BUILT in the proof,
`proof/page/player.mjs`, `answerLibrary`; about 25 lines):

THE DOOR, AND WHAT KEEPS IT FROM BECOMING "THE PLUGIN SERVES ARBITRARY
RESPONSES TO ITS PAGE". It is not a server and not a general interception:

1. A FIXED PREFIX. Only a `GET` of `<the page's own origin>/_block/<id>`
   is answered by it: the path is exactly the prefix and one content id
   written the one canonical way (59 characters), with no query and no
   fragment. Every other request goes to the network untouched and is
   subject to the page's policy as before. The prefix is a constant of the
   page, not a parameter.
2. CONTENT-ID CHECKED. The answer is the bytes whose sha2-256 the address
   itself names, or no answer (502). The plugin cannot choose what a given
   address answers: whatever the plugin, the host or anyone between sends,
   only the one byte string that the id names passes. An address therefore
   means the same bytes for every page, every viewer and every peer.
3. BYTES ONLY. The answer is `200` (or `206` for a `Range` of the same
   checked block) with exactly these headers and no other: `Content-Type:
   application/octet-stream`, `Content-Length`, `Content-Range` (206).
   (It is never a response of a server, so the data-only set the read
   door carries, `nosniff` and `sandbox; default-src 'none'`, has nothing
   to act on here: the object exists only in the page's memory.) Never a
   content type that a browser runs or
   renders, never a redirect, never a cookie, never a header from the
   plugin or the host passed through.
4. ONLY TO CODE THAT ASKED BY `fetch`, AND ONLY AS DATA. The answer is a `Response` object handed to the caller of
   `fetch` in the same page: it is never a navigation, never a frame's
   document, never a script or style source, never in the HTTP cache. The
   bytes go to Media Source, which decodes and does not execute.
5. NOT A WAY TO READ THE STORE. The plugin's `block(video, cid)` answers
   only an id that the checked manifest of that video names (the init or a
   segment): the page cannot use it to fetch any block of the account.
   (AS BUILT it does not answer the manifest's own id either: the page
   never needs the manifest, `play` answers the playlist made from it.)
6. SIZE: one block, at most 1,040,000 bytes; larger is refused.

HOW THE LIBRARY'S `fetch` IS CAUGHT (RULED 2026-12-13 with the platform's
builder): the page wraps its own `window.fetch` for that one prefix and
hands the caller a `Response` built from bytes its own plugin returned.
No platform change and no door at the supervisor. A SERVICE WORKER IS NOT
BUILT AND NOT PROPOSED: it would make a real same-origin address space
that a navigation or a `<script src>` could name. Longer term: propose to
the library an option for its HTTP function, and drop the wrapper.

The six bounds are PsiTube's own discipline. Three are kept as TESTS:
- 2: the content id is checked in the page-side function as well as in
  the plugin; a peer's bytes and the host's bytes pass the SAME check
  (`isBlock`). TESTED on the real page (`ui/test/real.mjs`): a plugin
  that answers other bytes gets 502 and no bytes, and a video whose
  fourth segment the plugin lies about stops before it.
- 4: the answer is a `Response` to the caller of `fetch` and nothing else.
  TESTED on the real page: a `<script src>` naming a block gets the
  node's 404, as does the page's own `fetch` unwrapped; no cache, no
  service worker; when the player stops the page's own `fetch` is back.
- 5: the plugin answers only ids the checked manifest names. TESTED in
  the plugin against a host that can lie (`client-plugin/tests/playing.rs`).

AS BUILT (step 2, 2026-12-13): `ui/src/blocks.mjs` (`checkedBlocks`, the
one function; `answerBlocks`, the wrapper, which returns what undoes it),
`ui/src/block-loader.mjs`, `ui/src/player.mjs`. The site has NO `_spa`
file, so `/_block/<id>` is a 404 at the node: the name exists only inside
the wrapped `fetch`. The site's policy is the file `site-settings/_csp`
(`connect-src 'self' blob: wss://x-swarm.{{root}}`: the page's own origin,
the playlist it made, and the network's tracker; nothing else can be
connected to even by a library that tried). Two things the policy made
plain when the page first ran under it: an inline `style` attribute is
refused (the page sets the property instead), and the playlist, a `blob:`
address, needs `blob:` in `connect-src`.

WHAT THE HOST SENT IS COUNTED AT THE ONE FUNCTION, not from the library's
reports: a segment is "from the host" when `block` fetched it, even if a
peer began it or the library dropped the request, since the reader paid
for it. "From other viewers" is a segment the library reports as a peer's
that `block` never fetched.

A SEGMENT A PEER BEGAN AND THE HOST FINISHES (RULED): the page fetches the
WHOLE block from the host and answers the part the library asked for, so
that every byte from the host is checked. No `Range` is passed through to
the host. The viewer pays for the whole block in that case.

THIS IS WHY NO READER TICKET IS NEEDED, at any read level. The ticket
exists for a `src` that cannot carry a session. Here no `src` reaches a
host: hls.js feeds Media Source from bytes the page's plugin fetched with
the reader's own session (or with none, for a public file). The open
question on the ticket can stay open as far as PsiTube is concerned.

Cost, UNVERIFIED: each segment crosses page, supervisor and plugin (up to
1 MiB copied at each crossing). AS BUILT the crossing between page and
plugin is JSON, so a block is HEX there (twice its size as text, made and
parsed once each way). Not measured; a bytes crossing is the platform's
to give. XFILES.md says the same of the Files page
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

EXACTLY WHAT DIFFERS WHEN IT IS OFF: the sharing library is not loaded
(3.1). No tracker socket is opened, no `RTCPeerConnection` exists, nothing
is sent to or received from any viewer; the page asks no pass and no STUN
address; every segment is one request to the host through the plugin.
Nobody learns the viewer's address but the host. Turning it off during
play destroys the engine and its peers at once and play goes on from the
host (the player is made again at the current time; NOT BUILT).

When it is ON: both directions. The person receives from peers and gives
to peers what they already hold in memory for this video (the library
keeps segments in memory only, bounded; nothing is written to disk and
nothing is given after the page closes). One switch, as the owner said it;
"receive but do not give" (`isP2PUploadDisabled`) exists in the library
and is NOT offered: a swarm of takers gives nothing.

WHAT THE PERSON IS SHOWN (BUILT as the page against dummy hooks: `ui/`,
`npm run mock`; the words are `ui/src/words.mjs` and nowhere else). The
setting has a screen of its own (`#/sharing`), never a line in a
drop-down. In order, above the buttons:

> Share video with other viewers
> It is off. Every segment of a video comes from the host, and you pay
> the host for what you watch from it.
>
> What turning it on does
> - Segments of a video come from other people watching it, when they
>   have them. The host does not charge you for those.
> - Your device gives the segments it has to other viewers while you
>   watch. That uses your upload.
> - When no viewer has a segment in time, it comes from the host as
>   before, and you pay the host for it.
>
> What other people can see
> - Other viewers of the same video see your network address (your IP
>   address) and can tell that you are watching that video.
> - The network's tracker, which runs on the network's own nodes, sees
>   your account and which video you are watching. No outside service is
>   used.
>
> Every segment from another viewer is checked against the video's own
> record before it is played. Another viewer cannot change what you see.
>
> While you watch, the player says where the segments came from, like
> this: "14 of 30 segments came from other viewers"
>
> It stays off until you turn it on here, and you can turn it off again
> at any time. Your choice is kept in your own files, sealed, and follows
> your account to your other devices.
>
> [Keep it off]  [Turn on sharing]

THE SETTING is `peer_sharing` in the file `@<account>/apps/psitube/settings`,
through common-lib `openSettings` (sealed by the vault with this app's
key). Only the value `true` is on: no file, a file that cannot be read,
and any other value are off. Turning it on or off is the one moment the
file is written (the person pressed the button; reading asks nothing).
In the mock the seal and the file are memory; THE REAL TWO (the vault's
`seal` / `unseal` and the plugin's `settings_read` / `settings_write`
through Files) ARE NOT WIRED YET.

ONE PLACE DECIDES whether the player may share (`ui/src/sharing.mjs`,
`sharingState`): "unavailable" where the browser has no
`RTCPeerConnection`, "guest" where nobody is signed in (a pass names an
account), else the setting. The player is started with sharing only in
the state "on".

Sharing is NOT OFFERED where the browser has no `RTCPeerConnection` (for
instance where a frame's policy forbids it): no switch, no link, and one
sentence, "This browser cannot share video with other viewers. Every
segment comes from the host." An account whose setting says on is still
played from the host there. Off loads no library, so nothing is lost.
Safari inside a cross-origin frame is UNVERIFIED until a real device.

Under the player, always, for this play: with sharing on, "14 of 30
segments came from other viewers" (of the segments taken so far); with
it off, "All 30 segments came from the host"; then who pays the host, in
the same sentences the terminal view uses. BUILT in the mock, from counts
a dummy player reports. The bytes line of the proof ("From the host:
12.4 MB (you pay) · From viewers: 30.1 MB (free) · Sent to viewers:
8.0 MB") comes with the real player in step 2.

A guest whom the node asks to sign in before it answers more sees "Sign
in to keep browsing" and a button, never an error (D4, P5).

NOTHING OF THE SETTING IS KEPT IN THE BROWSER (the owner's rule: an app
uses no localStorage; BUILT, `ui/src/sharing.mjs`). The copy common-lib's
`openSettings` works from is the page's own memory, gone with the page.
Every load reads the sealed file through the plugin; the page draws at
once with the defaults (sharing off) and ONLY THE PLAYER WAITS for the
read, so it is started once, as the person set it, and never first
without sharing and then again with it (which would fetch from the host
twice). What that costs, MEASURED once under the dock on the local
scratch node: first picture 52 ms after the frame began to load, the
player started with sharing on by 312 ms (looked for every 250 ms). What
is lost: common-lib's "ask the vault only when the file changed" (the
page no longer remembers which file it last opened), so the vault opens
the file on every load; it asks the person nothing. A test fails if any
file of `ui/src` names a store of the browser.

### 3.5 A video held sideways or upside down (BUILT: `ui/src/turn.mjs`; RULED by the coordinator: the page turns it)

A phone writes the pictures as its sensor lies and says in the file how
far to turn them (the track's matrix). The cutter carries that into the
init block unchanged (7.4). MEASURED (2026-12-13, the three engines in
Playwright's cache, Media Source): Chromium and Firefox turn the
pictures themselves, by a quarter either way and by a half; WebKit
turns nothing, and states the size unturned. Refusing such files would
refuse most phone clips, so where the browser does not turn, the page
does. No browser is asked its name.

- WHAT THE VIDEO SAYS is read from its own init block (`turnOf`): 0,
  90, 180 or 270. That block is where the fact is written, the manifest
  names it and its bytes are checked against its id; the player has it
  in hand when it plays. NOT COPIED into the manifest or the record (the
  coordinator's first word was to carry it there as a field): a second
  copy could disagree with the init, and it would change the manifest's
  packing, the service's table and action, the query and the plugin for
  a number the player already holds. If something that does not play
  the video needs the turn (a list that draws thumbnails upright, the
  terminal view), THEN it belongs in the record; say so and it is added.
  A matrix that is none of the four turns (a mirrored picture, a slant)
  is left as the browser shows it.
- WHAT THIS BROWSER DOES is asked of the browser, once a page and only
  when a video says a turn: a clip of the page's own (64 by 32, one
  picture, 2,571 bytes, ffmpeg's test pattern cut by this cutter, its
  init saying "a quarter turn") is given to a Media Source that is in
  no page, and the size the browser then states is read: 32 by 64, it
  turns; 64 by 32, it does not (`browserTurns`). The video's own stated
  size is NOT used: it tells nothing for a half turn or a square video,
  and WebKit states no size at all until the first picture is in.
- WHERE THE PAGE TURNS: the video stands in a box (`.screen`, 16 by 9
  as before, the picture whole inside it); for a quarter turn the video
  is laid out as that box on its side and turned (CSS), so the picture
  is as large as the browser's own turn would show it. THE BROWSER'S
  CONTROLS WOULD BE TURNED WITH THE VIDEO, so they are taken off and the
  page draws its own under it: Play/Pause, the place, the time, Mute,
  Full screen. FULL SCREEN IS ASKED OF THE BOX, not the video (a video
  the browser makes full screen is shown as the browser has it,
  unturned). PICTURE-IN-PICTURE IS SWITCHED OFF there for the same
  reason (the browser's small window shows the video alone).
  Where the browser turns, nothing of this is done: its own controls,
  full screen and picture-in-picture are as before.

SHOWN (`ui/test/page.mjs`, in Chromium, Firefox and WebKit; what is
checked is a PICTURE OF THE SCREEN, read back: the order of the test
pattern's bars): a video held sideways each way and one upside down are
upright in all three; turned by the browser or by the page, never both
and never neither; in WebKit the page's Play, Pause and place work and
the box made full screen shows the picture upright. And with the REAL
player on a node (`ui/test/real.mjs`, step 1b, the sideways video's
blocks): upright in all three, by the page in WebKit.

PLANTED AND CAUGHT, 24: the turn never applied (WebKit's steps fail),
always applied (Chromium's fail: turned twice), the browser's answer
wrong either way, a quarter turn the other way, upside down not turned,
the browser's controls or picture-in-picture left on, full screen asked
of the video, the page's Play, place and time, the quarter turn's and
the half turn's style, the player never handing the init over or
handing over the wrong block; and in reading the init: the longer
header's places, the sound's header, a mirror, a stretch, a header cut
short, a box past its parent. REMOVED after a planted fault showed no
walk needs it: a style rule for the box in full screen.

NOT SHOWN: Safari itself and an iPhone. From memory, not measured: an
iPhone's Safari makes only a VIDEO full screen (not a box), and shows a
video its own way when it does; if it also does not turn, full screen
there shows the picture on its side, and the page's "Full screen" would
do nothing. That needs a device to see.

## 4. Finding peers

### 4.1 The tracker (RULED: on the network's own nodes, admitted by the host's pass; BUILT: `packages/local/XSwarm`, shown live on a node)

The library needs a WebTorrent-style tracker on a websocket: a peer
announces "I am in swarm X" with some WebRTC offers; the tracker hands
each offer to another peer of X and carries the answer back. After that
the two talk directly and the tracker is out of it.

WHERE: a node-local service on THE NETWORK'S OWN NODES, at ONE FIXED NAME
under the network's root (say `x-swarm.<root>`), which is the one name
PsiTube's `connect-src` gains. Not at the host: a page may not connect to
a host, and a socket cannot go through `/outside.html`. Ruled with the
platform's builder, who sees no smaller way. A video kept at two hosts
has one swarm.

AS BUILT (2026-12-13), where it differs from the list below or settles
what the list left open:

- The tracker is the node-local Rust service `x-swarm` (package
  `XSwarm`; `psibase install --local XSwarm`), at
  `x-swarm.<root>/v1/socket?pass=…`. Its words are the crate
  `x-swarm-core`. It holds no key and no secret and has no timer.
- The host's door is `POST /v1/swarm-pass` with a session and the body
  `{ manifest }` (pssz). The owner and app are not asked: the door uses
  the read door's own rule (the asker's own live pin, or some account's
  pin that lets the asker read today) and the read door's own refusal for
  every other id.
- The pass is `{ chain, host, id, manifest, account, charged,
  expires_ms }` (pssz), signed by the host key as a fourth kind of
  statement with its own tag. `host` was added: the tracker looks the key
  up in the Hosts registry BY THAT ACCOUNT. `id` is 16 random bytes. In
  the address the pass is the hex of its pssz.
- THE NETWORK IT IS FOR (the Hosts builder's review, 3): `chain` is the
  chain id, as the host's session challenge is bound to it. The tracker
  compares it with its own node's chain id and takes no other; a host
  that serves two networks under one key cannot have a pass of one used
  at the other's tracker.
- THE TWO CLOCKS (review, 1): the host writes `expires_ms` by its clock
  and the tracker reads it by its own. They may differ by
  `SWARM_PASS_SKEW_MS` (30 seconds, the pass's own number, not the
  session check's five minutes) each way: the tracker admits from 30 s
  before the host made the pass until 30 s after the host's end for it,
  and REMEMBERS A USED ID AS LONG (`swarm_pass_forget_ms`), so a pass is
  still one socket inside the tolerance. A leaked address is therefore
  good for at most 60 seconds, once.
- COUNTED AND BOUNDED AT THE HOST (review, 2): each pass is a signature
  by the host key, so each is a request in the asker's usage, as a read
  door counts one, and a host gives an account in an app at most 12 a
  minute (`SWARM_PASSES_PER_MINUTE`; then 429 `too-often`, `Retry-After:
  60`). Both come AFTER the may-read rule: an id the asker may not read
  has the read door's one answer however often the asker asked, so the
  door stays no oracle. The door reads the pin and block tables read-only.
- WHO `charged` IS: always THE ASKER, as a read with a session is the
  reader's (`read::pays`). A pass is asked for with a session only, so
  the two agree: joining the swarm is the viewer's own choice, and its
  cost (one signature, one socket, a few small messages a minute) is the
  chooser's. Were it the owner's, any signed-in account could run up a
  channel's count by asking for passes.
  THE VIEWER'S WHO-PAYS LINE speaks of the host's bytes and follows the
  read door's rule: "You pay the host for the 16 it sent" to anyone
  signed in, on a public video too; "The channel pays ..." only to
  somebody not signed in, on a public video. It does not mention the
  tracker's work, which is requests, not video.
- THE KEY THAT SIGNS A PASS is the node's vault's (P-256), asked through
  the host function for every signature, and the tracker checks against
  the key the registry has. DURING A ROTATION NOT YET PUBLISHED (the
  vault signs with a key the chain does not have yet) passes fail at the
  tracker, as every other statement of the host fails for its readers;
  the video plays from the host meanwhile.
- Bounds built: one pass one socket (used ids kept until no clock within
  the tolerance admits them, in the node's own store); 4 sockets an account; 16 KB a message; 10 offers
  an announce; a burst of 20 messages then 2 a second, a socket; at most
  4 rooms a socket; a socket lives an hour; a frame that is not text
  closes it. Offers of one announce go to at most 64 peers looked at.
- WSS ONLY, AND NOT ON A LOCKED NODE (the node rules of 2026-12): a node
  refuses plain HTTP on every TCP port, loopback included, so the
  tracker's address is `wss://x-swarm.<root>/v1/socket` and never `ws:`;
  and a node does nothing without its vault key, so on a locked node the
  tracker is unreachable (as the host's door answers `locked` and gives
  no pass). The page then plays from the host and says so.
- THE SILENT AND THE FULL ROOM (BUILT): a socket that said nothing for
  two announce intervals (120 s) is closed and leaves its rooms when
  somebody else speaks or arrives (there is no timer; at most 8 a
  request, the longest silent first). A room keeps at most `max_peers`
  peers, A SETTING OF THE NODE'S OPERATOR, 2,000 where none is set
  (`POST /config {"max_peers": n}` to `x-swarm` ON THE NODE'S OWN UNIX
  SOCKET, 1 to 100,000, 0 for the default; `GET /config` says the bound
  in force; over TCP the door answers 403 to everybody, and no peer or
  page sets anything):
  a new peer is not taken into a full room (its page plays from the
  host); one that is in keeps its place. The count an announce is
  answered with is the room's own kept count. A KEPT COUNT THAT IS WRONG
  PUTS ITSELF RIGHT at the next announce in that room, with no scan of
  its own and no timer: an announce already walks the room's peers (as
  far as 65), and when that walk reached the room's end, what it saw is
  written as the count. A room larger than what is looked at is not
  corrected (its size is not known from the walk).
- NOT CHARGED (4.1.1).
- A NEW PASS WHEN THE SOCKET CLOSES (BUILT, `ui/src/player.mjs`; shown,
  10). The library tells nobody that its tracker socket closed and only
  tries the SAME address again, whose pass is used by then; and it reads
  its tracker's address only when it joins a swarm, so
  `applyDynamicConfig` with a new address alone changes nothing (read in
  p2p-media-loader-core 5.0.0, and seen: the first try asked for a pass
  and never used it). So the page watches the sockets it lets the library
  open (`watchTracker`: its own `WebSocket` wrapped while the player
  lives, for the tracker's address only, put back when the player stops)
  and, when one closes, asks the plugin for a pass, LEAVES THE SWARM AND
  JOINS AGAIN with the new address. THE COST: the peers of the old socket
  are let go with it and found again. At once after a socket that had
  opened; after one that never opened, no sooner than 5 seconds, doubling
  to a minute, so a tracker that is down is not asked for twelve passes a
  minute. No pass (the host refuses, or is not reached): the video goes
  on from the host. Longer term: ask the library for an event on its
  tracker socket and a way to change the address without leaving.
- Shown on a psinode-rs scratch node over wss, WITH THE HOST'S OWN
  PASSES: a pass of the host whose door is asked is always asked of that
  door with a real account's session and signed by the key in the node's
  vault (nobody else has it, so no walk signs for that host). The
  tracker's walk (`packages/local/XSwarm/live/tracker.mjs`): who is let
  in, the rooms, the bounds, a real pass 62 seconds old. What only a
  host's signature can show (another network, the edges of the two
  clocks' tolerance, a used pass remembered past its end, each host's
  pass checked against THAT host's key) is walked with A SECOND HOST OF
  THE SCRATCH REGISTRY WHOSE KEY IS THE TEST'S OWN (no node runs it).
  The plugin from the door to the tracker in one run
  (`client-plugin/tests/live.rs`). The library in a browser against it
  (10).

THE RIGHT TO JOIN IS STILL THE HOST'S DECISION, carried by a pass:

- The plugin asks the host, the normal way out, with the viewer's
  session: `POST /v1/swarm-pass { manifest }`. The host
  answers only where the asker MAY READ THE MANIFEST BLOCK TODAY, by the
  same function as the read door and in the same words when not.
- The pass is the host key's signature over `{ chain, host, id,
  manifest, account, charged, expires_ms }`: the network, the manifest
  id, THE VIEWER'S ACCOUNT, who is charged for the tracker's work (the
  viewer), good for 30 seconds by the host's clock.
- `wss://x-swarm.<root>/v1/socket?pass=…`. The tracker checks the
  signature against the host's key on chain, the expiry, and that it has
  not seen the pass's id (ONE PASS, ONE SOCKET), then upgrades. NO
  ANONYMOUS SOCKET: a guest, even of a public video, cannot share.
- The socket is bound to that ONE video: every message on it is filed
  under the pass's manifest id whatever `info_hash` it states, and a
  socket is one peer id. Someone admitted for video X cannot reach the
  peers of video Y by naming Y's hash, nor speak as another peer.
- The tracker carries three kinds of message (announce, offer, answer),
  copies only their known members, and drops everything else. IT NEVER
  RELAYS MEDIA.
- A reader taken off a list gets no new pass. A socket lives at most as
  long as the tracker says (PROPOSED: one hour, then a new pass); a
  socket that drops needs a new pass (the page fetches one and joins
  again with the new address; BUILT, see "as built" above).

The pass rides in the socket's address because a browser's socket carries
no header: XIntro's ticket has the same shape for the same reason. It is
good once and for seconds, so an address that leaks afterwards admits
nobody.

WHAT THE TRACKER LEARNS: which ACCOUNT is watching which video now (the
pass says both), each socket's network address, the offers and answers it
passes (they contain the peers' candidate addresses), and the two counters
the library puts in each announce (`uploaded`, `downloaded`: bytes this
peer exchanged with peers). It learns nothing of which segments move, and
it sees no media. WHAT A PEER LEARNS: the network address of each peer it
connects to, and that that address is watching this video. Not the
account: the peer id is random for each play.

WHAT IT COSTS, AND WHO PAYS: one socket a viewer who shares, and one small
JSON exchange for each announce (the interval is the tracker's to state;
PROPOSED 60 seconds; the proof says 20) and each offer passed. The
viewer's account is charged for it on the subjective side at the node
that runs the tracker, as for any request it makes of that node.

ABUSE BOUNDS, PROPOSED: at most 4 swarm sockets an account; a message at
most 16 KB (an announce with 5 offers is about 6 KB; the proof allows 65);
at most 10 offers an announce; a rate allowance per socket as XIntro's
(burst 20, 2 a second); at most 2,000 peers a swarm kept in memory, the
oldest silent ones dropped first; a socket silent for two announce
intervals is closed. Nothing is written to disk but the used pass ids
until they expire.

THE WIRE FORMAT on the socket is the library's (JSON text frames), not
pssz: it is the protocol of a library we do not own, at the one door that
speaks to it. The pass is pssz (JSON in the proof). Said here because the
project's rule is pssz/pjson for our own data: this is the exception and
its reason.

A PEER THAT LIES IS DROPPED, NOT BANNED (seen in the proof): the library
closed the lying peer at the first wrong segment, and connected to it
again at a later announce, taking true segments from it. Each new lie
costs one segment's download and is caught the same way. A ban for the
rest of the play would need the page to remember the peer id (random, so
a liar can change it by reloading): NOT BUILT, and of limited worth.

### 4.1.1 Charging the tracker's work (RULED: not charged for now; the intended end is written here)

THE RULE IT FOLLOWS: whoever is signed in pays for what they do. A socket
at the tracker exists only for a signed-in account (no pass, no socket;
a guest cannot share), and the pass names that account (`charged`,
always the asker). So THE VIEWER WHO TURNED SHARING ON PAYS FOR THE
TRACKER'S WORK ON THEIR SOCKET. Never the channel (or any signed-in
account could run up a channel's bill by joining), never the app.

WHAT IS COUNTED: requests, not bytes and not time. One at admission (the
pass's signature check and the registry read), one for each message the
socket sends that the tracker acts on (an announce, an answer). Messages
the tracker refuses for rate are not counted (they cost it nothing but
the read). A socket's hour and its rate bound (a burst of 20, then 2 a
second) cap what one socket can cost: at most about 7,200 requests an
hour, in practice one announce a minute and a few answers.

WHO IS PAID: the operator of the node that runs the tracker.

RULED 2026-12-13 (the coordinator): B FOR NOW. ONE NETWORK TRACKER at
`x-swarm.<root>`, FREE UNDER ITS BOUNDS (a pass is required; a host
gives 12 a minute; 4 sockets an account; the rate; the room's 2,000
peers; the silent closed). NO CHARGING IS BUILT, and the site's content
policy is not widened to other hosts' domains.

A IS THE INTENDED END, and waits:

A. THE SWARM OF A VIDEO IS AT ITS HOST. The page asks the tracker on the
   node of the host that signed the pass (`wss://x-swarm.<the host's
   domain>/v1/socket`, the domain `play` already answers), and that
   tracker admits only passes signed by ITS OWN node's host. The
   tracker's requests are added to the account's usage row at that host
   (`requests`, the row its reads and passes are already counted in),
   priced as any request there, refused when the allowance is used up.
   ONE PAYEE, ONE BILL, NO NEW RELATIONSHIP: the viewer already pays
   that host for what they watch. It needs an action in XFiles that
   `x-swarm` alone may call (`count(account, app, requests)`), the
   tracker refusing a pass that is not its node's host's, and the
   page's tracker address taken from the host's domain.
   WHY IT WAITS: that last step means the site's content policy names
   `x-swarm` at hosts' domains instead of the network's root alone, a
   widening that is hard to take back once pages depend on it; and
   whether a viewer reaches a host that is not their own at all is the
   owner's pending decision (10.2). A is decided with it.
B. (as built) the network's one tracker. Charging it "as any request of a
   signed-in account at that node" would need the platform's subjective
   billing of a node's requests (not built, P5), for a socket that has
   no session at that node, only another host's pass. So it is free
   under its bounds.

### 4.2 Signalling and the limit across networks

Signalling (offers and answers) goes through the tracker above and
nowhere else. For two browsers to connect directly each needs an address
the other can reach:

- ON ONE MACHINE OR ONE LOCAL NETWORK: host candidates are enough;
  `iceServers: []`. This is the proof.
- ACROSS THE INTERNET, each behind a home router: each browser must learn
  its public address from a STUN server, or no pair connects. PROPOSED:
  the STUN service of the network's own relay (the swarm's entry lists it;
  `GET /v1/ice` at a host that runs a relay already has the address), and
  ONLY a `stun:` address. A host that runs no relay: sharing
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

WHO PAYS THE HOST FOR A SEGMENT IT SENDS (the read door's rule,
`wire::read::pays`; PsiTube adds nothing). WHOEVER IS SIGNED IN PAYS FOR
WHAT THEY READ, AT EVERY LEVEL; the channel pays only for a public video
read by somebody who is not signed in:

| video's level | viewer | pays |
|---|---|---|
| 1 public | a signed-in account (the channel's own too) | the viewer (`bytes_out`) |
| 1 public | nobody signed in (a guest) | the channel (`public_out`) |
| 2 signed-in | any signed-in account | the viewer (`bytes_out`) |
| 3 listed | a listed account, in PsiTube | the viewer (`bytes_out`) |
| 2 or 3 | a guest | nobody: refused (`sign-in`); the page says "Sign in to watch" |

A signed-in viewer with nothing left is refused a public video too (429);
the charge does not fall to the channel.

PROPOSED DEFAULT FOR A NEW VIDEO: level 2. That is the owner's sentence
("if they turn it off they pay to download from the server themselves"):
the viewer pays for what the viewer takes from the host. Level 1 is the
channel's choice, made with the standing sentence at that moment: "Anyone
can watch this. You pay the host for views by people who are not signed
in."

BYTES FROM A PEER ARE NOT BILLED BY ANYONE: the host did not send them and
does not see them. The tracker's messages are requests, not bytes (4.1).
A segment a peer began and the host finished is billed for the bytes the
host sent (the `Range` it answered) and no more.

WHEN THE PAYER HAS NOTHING LEFT the read door answers 429
`over-allowance`. For a viewer who pays: the page asks to fund the host
(the standing rule: an app asks for more, never shows the raw refusal);
segments from peers still play meanwhile. For a public video whose channel
has nothing left: the host serves no guest; a signed-in viewer pays for
itself and is served as before. (A viewer the host refuses cannot
start from the swarm alone: the manifest and the init block come from
the host. PROPOSED later: peers also serve those, checked against their
ids like any block.)

WHAT A POPULAR VIDEO COSTS. Take a 100 MB video, 1,000 views, a host price
of P per GB, and `f` the share of bytes that came from peers:

- PUBLIC, every viewer a guest, no sharing: the channel pays 100 GB × P.
  (A guest cannot share: the setting is an account's. So the channel's
  bill for guests is never lowered by a swarm; a signed-in viewer of a
  public video pays for itself, as below.)
- PUBLIC, SIGNED-IN viewers sharing: each pays (1 − f) × 100 MB × P. The
  first seconds of every play come from the host (3.3), so f is below 1
  even in a full swarm; the library's authors speak of 50 to 90 percent
  for popular content (UNVERIFIED; the proof's two-viewer figure is in the
  report and is not a forecast).
- SIGNED-IN level (the default): the channel pays nothing for views, only its
  storage. Each viewer pays 100 MB × P with sharing off, and
  (1 − f) × 100 MB × P with it on. THE SAVING IS THE VIEWER'S OWN, which
  is exactly why the setting is the viewer's.

A video nobody else is watching has f = 0 whatever the setting.

THREE THINGS TO SAY PLAINLY (the platform's builder asked for them here):
WITH SHARING ON THE VIEWER STILL PAYS THE HOST for every segment no peer
had (or gave in time), and for the manifest and the init block. WHAT THE
UPLOADER'S VIEWERS GIVE EACH OTHER COSTS THE UPLOADER NOTHING, at any read
level. And the player shows the person the count that is the reason to
opt in, in segments and not only in megabytes: "14 of 30 parts came from
other viewers". The same kind of line, as an example, is on the opt-in
screen (3.4).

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

DECIDED (2026-12-13, the owner through the coordinator): `mp4box` is
approved and in the tree (2.6.0, BSD-3-Clause, no dependencies).
`mp4-muxer` was NOT fetched: ITS AUTHOR HAS DEPRECATED IT ("superseded
by Mediabunny"), and it brings two more packages. So candidate A is half
taken: demux and fragment-writing with mp4box alone, NO ENCODING (7.4).
Re-encoding in the browser, and with which muxer (the successor,
Mediabunny, is candidate B and is not approved), goes back to the owner
as a new question now that the remux is shown.

LATER THE SAME DAY (2026-12-13, the owner in the coordinator's terminal):
Mediabunny 1.66.5 was APPROVED for one download (MPL-2.0; the registry
entry was read by the coordinator), and then, before it was fetched,
RE-ENCODING WAS DROPPED from the plan: "re-encoding in the browser seems
like a performance kill". NOTHING WAS FETCHED. What a file needs beyond
re-cutting is now sought in the store instead (a segment as a file of
several blocks; codecs kept as they are and the browser asked whether it
can play them).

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
  own bounds: the manifest block (about 21,200 segments, 1.3), the
  account's quota at the host (507 is turned into "ask for more room"),
  and the app's list block if it names every segment (PROPOSED: the list
  names the manifest and the manifest names the segments, so `named`
  follows one level down; ASK H4). v1 limit, chosen and a setting of the
  service: 4 hours or 4 GB a video, whichever is first.

### 7.3 A video already prepared (BUILT: the plugin's `upload_*`, the page's Publish screen)

The page also publishes a video that is ALREADY PREPARED (the person
chooses that on the Publish screen; an ordinary file is 7.4): its files are its blocks (a packed manifest, an init,
the segments; `fixture/blocks-pssz` is one), each at most 1,040,000
bytes. No library was fetched for this. The page reads no file's inside:
it hands each to the plugin.

- `my_hosts()`: the account's own hosts with their domains (the
  registry's `hosts_of("")`, then each host's row). No host is contacted.
- `upload_block(host, bytes)`: stores one block at `host`, which must be
  on the account's own list; a host that is not is asked nothing. The
  node at the domain must say it is that host. A block that opens as a
  manifest is noticed. At most 4,096 blocks an upload.
- `upload_adopt(host, read)`: ONE ROOT ORDER adopts the one manifest
  stored and exactly the blocks it names (every one must have been
  stored in this upload; what it does not name is left to the host's
  window), counts them onto what the account's root already said, and
  says who may read them: `2` anyone signed in (a share in the order),
  `3` nobody else yet (no share: a block with none is its owner's
  alone). `1` (anyone, the owner paying for strangers) is refused here
  until its bound exists. The root is the newest video's manifest; the
  earlier videos stay adopted. Answers what the record needs (manifest,
  length, size, bytes).
- `upload_cancel(host)`: forgets the draft; the host frees what no root
  names after its window.
- then `publish`: the one transaction.

BYTES CROSS FROM THE PAGE TO THE PLUGIN AS A BYTE LIST: the calls'
parameters are `Vec<u8>`, never a `String` of hex. (MY READING of the
ruling, said because it could be read more strictly: common-lib's JSON
form of a byte list is hex text, and the page writes that form with
`toHex`, as the Files page and this page's settings file do. If the
ruling means the page must hand over a `Uint8Array`, that is a change in
common-lib's packing, not here.)

WHAT THIS IS NOT YET: 7.2's root orders as the upload goes (a video of
more than 4,096 blocks), resume, a thumbnail, a list of readers.

### 7.4 An ordinary video file, cut without encoding (BUILT: `ui/src/cut.mjs`, `cutting.mjs`, `cut-worker.mjs`; the plugin's `upload_manifest`)

A person chooses an ordinary MP4 or MOV on the Publish screen. The page
copies the file's OWN pictures and sound, sample for sample, into an
init block and fragments (`moof`+`mdat` for the pictures, then for the
sound) that EACH BEGIN AT ONE OF THE FILE'S OWN KEY FRAMES and fit one
block. NOTHING IS DECODED OR ENCODED. ffprobe reads the same packets
(time, size, key frame, the hash of the bytes) from the pieces put end
to end as from the file.

HOW.
- The file's top is read by box headers alone (16 bytes each) to find
  the index (`moov`); the media is not read to find it.
- THE INDEX IS CHECKED BEFORE THE LIBRARY SEES IT (`index`): every box
  inside its parent, every table's stated count no more than its own box
  can hold, the samples of all tracks counted.
- mp4box is handed ONLY `ftyp` and `moov`. It never reads the media: the
  page reads each segment's samples from the file itself, in runs, by
  the offsets in the index (each checked against the file's size), and
  gives them to mp4box's fragment writer.
- THE PLAN (`plan`): a segment is closed before the key frame at which it
  would pass 4 seconds or 1,040,000 bytes (the fragment's own boxes
  counted); it takes the sound that begins within its time.
- Each piece is stored (`upload_block`) before the next is made. THE
  MANIFEST IS WRITTEN BY THE PLUGIN (`upload_manifest(host, cut)`), with
  the manifest crate, from the ids the page names: each segment's size is
  what was stored, never what the page says, and an id not stored in this
  upload is refused. Then `upload_adopt` and `publish`, as in 7.3.
- The cutting runs in a thread of its own. The page ends the thread when
  it has said nothing for 20 seconds while it was its turn, and says so.

BOUNDS (all in `BOUNDS`, `cut.mjs`): a file of at most 4 GB; an index of
at most 48 MB held in memory; at most 1,000,000 samples in all tracks
(about 3.5 hours at 30 pictures a second with sound); at most 4,096
boxes walked; media read in runs of at most 4 MB; at most 4,094
segments (an upload's 4,096 blocks less the init and the manifest). At
any time the page holds the index and one segment.

WHAT IS CUT AS IT IS (each shown on a file made here with ffmpeg):
H.264 Baseline, Main or High, 8-bit, with AAC-LC sound or none; in MP4
or QuickTime (MOV); the index at the end (as cameras write it) or the
front; B-frames; frames that are not evenly spaced (they keep their own
times: uneven frame rate is NOT a reason to refuse); a video held
sideways (the file's turn is kept in the init and the size said is the
size shown: Chromium shows 360x640 for a 640x360 file turned a quarter);
a second sound track (the first is kept and the page says one was left
out).

WHAT IS REFUSED, IN WORDS, WITH WHAT THE PERSON CAN DO (`CUT`,
`words.mjs`), before anything is stored. These are the real cases that
would need encoding or another cutter:

| the file | code | why remux cannot do it |
|---|---|---|
| H.265/HEVC (an iPhone's default), VP9, AV1, 10-bit or studio H.264 | `video_codec` | PsiTube publishes H.264 for every browser; another codec needs re-encoding |
| sound that is not AAC-LC (Opus, MP3, Dolby, HE-AAC) | `audio_codec` | the same, for the sound |
| MORE THAN ONE BLOCK BETWEEN TWO KEY FRAMES (1,040,000 bytes with its sound) | `key_frames_heavy` | a segment must begin at a key frame and fit a block; only an encoder can put key frames closer or make the pictures smaller. THIS IS THE COMMON ONE: see below |
| key frames more than 60 s apart | `key_frames_far` | a segment plays at most 60 s (`MAX_SEGMENT_MS`) |
| a file already in fragments (a browser's recorder, a streaming download) | `fragmented` | not built: a different reader, no encoding needed; a later step |
| no pictures; two picture tracks; no key frame at the start | `no_video`, `many_videos`, `no_key_frame` | |
| too large or too long for the bounds | `too_big`, `too_long` | |
| cut short; not an MP4; a damaged index; reading that never ends | `cut_short`, `not_mp4`, `damaged`, `stopped` | hostile or broken input |

HOW MUCH OF WHAT PEOPLE HAVE DOES REMUX ALONE HANDLE. Not measured on
real phone files (none were used; nothing of anyone's was read). What
decides it is arithmetic: one group of pictures must fit 1,040,000
bytes, so with a key frame each second the file may run at about
8 Mbit/s, with one every two seconds about 4 Mbit/s. FROM MEMORY,
UNVERIFIED: phone cameras write 1080p H.264 at 12 to 20 Mbit/s with a
key frame about each second, and newer iPhones write HEVC unless set to
"Most Compatible". So MOST VIDEO STRAIGHT FROM A PHONE'S CAMERA IS
REFUSED (too heavy, or HEVC), and what is taken is video that was
already made for sharing: exports from an editor or a messaging app,
screen recordings at modest rates, downloads, 720p camera settings.
Shown here: a 1080p test file at 16 Mbit/s is refused with "2.6 MB
between two key frames"; 640x360 at 0.6 Mbit/s is cut.

A CHEAPER WIDENING THAN ENCODING for the heavy case was built and is
OFF: 7.5.

BROWSERS (2026-12-13; the builds in Playwright's cache on this machine,
headless: Chrome for Testing 159, Firefox 159, WebKit 27.2; nothing was
downloaded; `BROWSER=firefox|webkit` runs the SAME walk, every step):

- THE CUTTER'S PAGE (`ui/test/page.mjs`, the dummy hooks, the real cutter
  in its thread, then the pieces given to Media Source: from the start
  and after a seek). All of its steps in each of the three. What the
  first walk found, that WebKit does not turn a video held sideways, is
  now the page's to do (3.5), and the walk reads the screen to see it.
- THE REAL PAGE FROM A NODE (`ui/test/real.mjs`, psinode-rs: hls.js, the
  sharing library, the node's tracker over wss, WebRTC between pages,
  the content-id check, a lying plugin and a lying peer). Chromium,
  Firefox and WebKit: all 42 steps each, among them segments had from
  another viewer (Firefox 22 of 30, WebKit 21 of 30) and
  a lying peer's bytes thrown away. WEAKER IN THOSE TWO: they have no
  flag naming the one certificate to accept, so the scratch node's is
  accepted by the context's "accept any"; other addresses are refused by
  the walk's route alone.
- NOT WALKED IN FIREFOX OR WEBKIT: the walk under the dock (`dock.mjs`).
  It signs in with a passkey from Chromium's own virtual authenticator
  (a DevTools command); the other two have none, so Home's sign-in
  cannot be done headless there.
- WebKit here is Playwright's build of the engine, NOT Safari: Safari
  itself, and Safari on a phone (which, from memory, has
  ManagedMediaSource only), are NOT SHOWN.

SHOWN ON A NODE, UNDER THE DOCK (`ui/test/dock.mjs`, step 11; the real
supervisor, vault and plugin, psinode-rs): the first person chooses an
ordinary MP4 (1,062,952 bytes, 12 s), the page cuts it in its thread
with mp4box as the node serves it, stores an init and 4 segments through
the plugin, the plugin writes the manifest, the host adopts them, the
record is published with no further question, and the video then plays
through hls.js from the host's blocks (640x360, 12.0 s).

HOSTILE INPUT IS THE MAIN RISK, AND WHAT IS TESTED (`ui/test/cut.test.mjs`
without the library; `ui/test/cut.mjs` with it, on files):
- a file cut short at 120 lengths, index at the end and at the front:
  each refused before anything is handed over;
- an index that states four thousand million samples in a box of twenty
  bytes, counts beyond their boxes in each table, boxes past their
  parents, more boxes than the bound: refused by `index` before the
  library is called;
- 600 files with a damaged index (bytes of the good file's `moov`
  changed from a fixed seed), in a process of their own that is ended if
  it stops answering: each refused or cut; none thrown at the caller,
  none refused after its init was handed over, no block over the bound;
- single fields changed by hand (a second description part way, a
  picture of no bytes, a clock with no ticks, no width, a table that
  ends early, a chunk past the file's end): refused;
- pictures scattered through a 22 MB file: never more than 4 MB read at
  once;
- in the page: a thread that never answers is ended after its quiet
  time, the page says so and still answers; a refused file leaves
  nothing stored and no thread running.
WHAT IS NOT PROVEN: that mp4box cannot be made to loop or to allocate
without bound by a `moov` that passes `index` (600 damaged files found
none; that is evidence, not proof). The thread and its clock are the
answer to a loop. A thread that allocates until the tab dies is not
covered by anything here.

THE LIBRARIES, AND WHY TWO WAYS. `mp4box` is a dependency of the UI's
yarn workspace (`@psibase/psitube-ui`, as Forum's and Home's UIs are):
it has no dependencies of its own and yarn's lockfile binds its bytes
(the tarball's sha512 was checked against the registry's before yarn
fetched it, and yarn's cache entry compared with it file by file). It is
never built: `built: false` under the ROOT's `dependenciesMeta` (yarn
reads that field from the root only). The site carries its own browser
build unchanged (`libs.mjs`, `vendor/mp4box/`). The player's three
libraries are KEPT AS FILES in `ui/vendor/` instead (`VENDORED.md`): a
`yarn add` of them would have resolved 13 further packages afresh, at
versions never walked, to obtain files already held. The inconsistency
is accepted (the coordinator's ruling).

A FRESH CHECKOUT, AND WHAT IT NEEDS (a landing note, 2026-12-13). The
repository does NOT commit yarn's cache, for any package: no file under
`.yarn/` or `.caches/` is tracked (`.gitignore` 1: `.caches`; 56-58:
`/.yarn` but its `sdks`), `.yarnrc.yml` keeps the cache in
`.caches/yarn` with no global one, and the build's one install step is
a plain `yarn` at the repository's root (`web-apps.cmake` 30-44), which
fetches what the cache lacks. CI keeps `.caches` between runs with
`actions/cache` (`.github/workflows/ubuntu-builder.yml` 57-63), a
restored folder and not a committed one. So mp4box is carried as every
other yarn package is: bound by `yarn.lock` (version and checksum),
its archive in the cache of whoever has installed.
SHOWN on a new clone of this branch (2ff587a9a6): with no cache,
`YARN_ENABLE_NETWORK=0 yarn install` fails (every archive "blocked",
none asked for); given a copy of this worktree's `.caches/yarn` (1,064
archives, mp4box's among them) the same command ends well and changes
no tracked file, `node build.mjs` makes the site with
`vendor/mp4box/`'s three files (the same bytes as here), the 21 unit
tests and `test/cut.mjs` pass. There is no `proof/node_modules` in that
clone. A machine that lands this needs ONE install with the network, or
a cache that already holds `mp4box-npm-2.6.0-1b0df27d07-1c0b1af57c.zip`
(the same is true of every package the lockfile names).

PLANTED AND CAUGHT: the cutter, 41 (every bound, every refusal, the
plan's cuts, the sound's place, the fragment's own bytes, a sample
written with its whole run, a library fault thrown at the caller);
the plugin's `upload_manifest`, 7 (a block not stored named, the peak
not counted, the order, the init, another host's upload, answered and
not stored, a size invented); the page, 13 (a file's own fault said as a general failure, reading that
never ends waited for, the thread left running, the next piece made
before the last is stored, a piece the host did not take passed over,
the manifest not written, its segments or init misnamed, what was left
out not said, progress not said, the wrong choice already made, a
sideways video's size, the format not named).
REMOVED AS UNREACHABLE after a planted fault showed them so: a check of
the track's clock, of a short read, of the id's length in the plugin, of
the init's size, and a second "already in fragments".

### 7.5 A group of pictures in several segments (BUILT, OFF: `SPAN` in `ui/src/cutting.mjs`; DISPROVED by runs, 2026-12-13)

THE IDEA (the coordinator's, to take heavy H.264/AAC files without a
library): where the pictures between two key frames do not fit one
block, do not refuse; lay them in several segments, each as full as a
block takes. All but the first of those do NOT begin with a key frame.
"One segment is one block" and the manifest stay as they are. One
picture that fits no block alone is still refused (`picture_heavy`).

WHAT HOLDS. The cutter does it (`plan(video, audio, bounds, span)`): the
16 Mbit/s 1080p file that is refused today (2.6 MB between key frames)
is cut into 8 segments for 3 s, 26 for 12 s, each within a block, and
ffprobe reads the same packets from the cut as from the file. Chromium
and WebKit, given the pieces in order from the start, play them
through. Light files are cut exactly as without the setting.

WHAT FAILS, and why the setting is off:

1. A PLACE ASKED FOR INSIDE SUCH A SEGMENT IS NOT SHOWN. Measured with
   the real player (hls.js) on a node, a 12 s video of 26 segments, the
   place 5.57 s in the middle of segment 12 (no key frame): hls.js asks
   the host for segment 12 and those after it, never for segment 11
   which holds the key frame; the browser can show nothing of segment
   12, and the first picture shown is the next key frame's: 5.87 s in
   Chromium, 6.03 s in Firefox, 5.83 s in WebKit. The video then plays
   on. With a key frame each second that is a third of a second late;
   it is as late as the key frames are far apart (the cutter allows 60
   s), and the block that was asked for and not shown is paid for.
2. FIREFOX LOSES THE REST OF THE FIRST GROUP even from the start. Given
   the pieces in order (Media Source, no hls.js), Firefox 159 keeps
   0-0.233 s (the first segment), nothing of the two segments that
   finish that group, and is whole again from the next key frame (0.967
   s): a hole of 0.7 s at the start. Later groups it keeps whole.
   (`forum-build/psitube/notes/browsers/span-ranges.mjs` prints each
   browser's ranges piece by piece.)

NOT RUN, because the above already decides it: segments from another
viewer for such a video (the scratch host signs a pass only for a video
it keeps, and this one was not stored there). Nothing in the sharing
path looks at key frames (segments are named by number and checked by
id), so I expect it to hold; it is not shown.

PLANTED AND CAUGHT, 19: the setting ignored or always on (in the plan,
the cutter, the thread, the page, the app's constant), a piece over a
block or closed early, one picture over a block taken, its boxes not
counted, sound counted twice, in the wrong piece or left out at the
end, the light segment before a heavy group left open, the end of a
file whose last group was in pieces (a real fault of mine the test
found first), a refusal with no sentence.

NOTHING IS BUILT AROUND THESE (the coordinator's word: no workaround
layers). The setting is one constant, `SPAN = false`; `?span=1` turns
it on in the page for working on it only (`ui/mock`). What would make
it hold is a player that goes back to the segment with the key frame,
which is a change to how hls.js is driven, or encoding (7.1).

## 8. Asks of other builders (nothing here edits their areas)

HOST (x-files):

- H1. BUILT on this branch, in the host's own crate (4.1, "as built"):
  `POST /v1/swarm-pass { manifest }` with a session -> the host key's
  signature over `{ chain, host, id, manifest, account, charged,
  expires_ms }` (pssz), only to an account that may read the manifest.
  READ BY THE HOSTS BUILDER (sound in shape; three changes asked and
  made: the clocks' tolerance, counting and a cap a minute, the network
  in the pass). It lands with PsiTube.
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

- P1. RULED: PsiTube's own `_csp`: `connect-src 'self'` plus
  `wss://x-swarm.{{root}}`; no host, no outside name. (The second guard
  on the library's defaults.)
- P2. RULED: 3.2 as written, the wrapper in the page only; no platform
  change. A part handed over by reference across page, supervisor and
  plugin is the platform builder's, queued and unmeasured; nothing here
  waits on it.
- P3. RULED: the tracker is a node-local package like XIntro and OURS to
  build. "The host key read from the chain" is the Hosts registry.
- P4. RULED: the frame's sandbox and allow attributes are the dock's.
  The page detects `RTCPeerConnection` and does not offer sharing without
  it (3.4). Safari in a cross-origin frame: UNVERIFIED.

HOME / DOCK:

- D1. Settings (full frame) lists PsiTube's "Share video with other
  viewers" with the same sentence, since it discloses the person's
  network address to other people. The value lives in PsiTube's settings file; if
  Home cannot read another app's sealed file, PsiTube answers it over the
  app's own channel.
- D2. Nothing in the dock bar: the cost line is under the player, in the
  app. The fuel bar already pulses per transaction, and a view is not one.
- D3. "Fund this host" from an `over-allowance` during play: the standing
  ask-for-more flow, opened by PsiTube's request.
- D4. WHO BROWSES (RULED 2026-12-13 by the coordinator): guests may
  browse public video records, and the app pays for those requests
  itself. THERE IS NO GUEST-BUDGET SETTING OF PSITUBE'S (an earlier
  wording of this ruling had one; withdrawn the same day). Built: which
  records a guest is answered (section 2).
- P5 (ANSWERED 2026-12-13 by the platform's builder; nothing of ours to
  design). The owner's standing rule covers it: an app that answers a
  no-user request accepts the bill itself, as a SUBJECTIVE charge paid to
  the node that hosts it. THE CAP is the app account's prepaid deposit at
  that node plus the node's grace (only the host may draw on it; the
  node's admin sets the grace per account). So PsiTube's "guest budget"
  is simply what `psitube` deposits with each host. Past deposit plus
  grace the node refuses, with a cause word of its own in the refusal so
  that a page can tell it from "sign in required"; PsiTube's page shows
  both as "Sign in to keep browsing", never as an error. That build
  (charging a public app's no-user requests to its account at the node,
  and the refusal) is the platform's, queued there; NOT BUILT. A query is
  read-only, so `psitube+1` could never have held a count itself.
  UNTIL IT EXISTS `psitube` DOES NOT CALL `setPublic`: on a network
  whose gate is on, a guest is asked to sign in at once (the same
  sentence), and the app takes no bill it cannot bound. On a network
  whose gate is off (the demo chains) guests browse public records now.

## 9. The proof (BUILT: `proof/`; what stands in for what)

Run, from `proof/` after `npm ci --ignore-scripts`:

    node --test "test/*.test.mjs"          # 20 tests of the pure code
    PLAYWRIGHT_CORE=<a directory holding playwright-core> \
      node run.mjs <a clip cut by ffmpeg into fMP4 HLS> <a directory for the blocks>

It drives headless "Chrome for Testing" (the build in Playwright's cache;
the open Chromium build has no H.264) with a profile Playwright makes and
removes, and refuses every address that is not 127.0.0.1.

| in the design | in the proof |
|---|---|
| the host's read door, reached through the plugin | a server on 127.0.0.1 (`server.mjs`) that answers `/_block/<cid>` whole or by `Range` and logs each request with the page that made it; the page's `block()` asks it directly |
| the host's pass door and key | the same server signs passes with a P-256 key made at start, for anyone who asks (no session, no check of who may read) |
| the tracker service on the network's nodes | `tracker.mjs` on 127.0.0.1, about 110 lines, with websocket framing of our own (`ws-min.mjs`; no library was fetched): admission by pass, the three messages, nothing else |
| upload and in-browser transcoding | a clip made by the ffmpeg already on this machine (a test pattern and a tone, 60 s, 640x360; no outside file) and cut into fMP4 by ffmpeg; `cut.mjs` names each piece by its content id and writes the manifest. NOTHING IS ENCODED IN A BROWSER |
| the manifest as pssz | THE SAME: `cut.mjs` packs it and the page opens it with `psitube-core` built for a browser (`proof/manifest`; `npm run manifest`) |
| the pass as pssz | the same members as JSON (step 3 replaces it) |
| PsiTube's record, the chain, sessions, read levels, billing | none. Bytes are counted on both sides and compared; nothing is billed |
| STUN from the network's relay | none: `iceServers: []`; the peers' candidates are this machine's own interface address |
| the setting in the person's sealed settings file, and its words | a query parameter of the test page; the cost line is drawn, the opt-in is not |
| a lying peer | a page told not to check what its "host" sends, and a server that gives that one page three segments with one changed byte |

What is real in it: hls.js 1.7.5 and p2p-media-loader 5.0.0 as published,
unmodified; the one configuration function; the content-id code of the
tree (`common-lib/src/cid.ts`, the same file in Node and in the page); the
check on every block from either source; the playlist built in the page
from the manifest; WebRTC data channels between separate browser contexts.

WHAT IT SHOWED (2026-12-13; four runs, each 28 checks passed and none
failed; 30 segments of 2 s, 7.52 MB, the largest 265,456 bytes). How much
came from the peer differed from run to run with the moment the two
browsers connected; the two extremes seen:

| page | sharing | from the host (page's count and the server's log agree) | from peers | segments by peer |
|---|---|---|---|---|
| A, first and alone | on | 7.52 MB | 0 (it sent 3.51 to 6.28 MB) | 0 of 30 |
| B, after A had it all | on | 4.02 MB to 1.43 MB | 3.51 MB to 6.09 MB | 14 to 24 of 30 |
| C | off | 7.52 MB | 0 | 0 of 30 |
| V, beside a lying peer | on | 5.26 MB to 1.49 MB | 2.50 MB to 6.27 MB | 9 to 24 of 30 |

- B took its later segments from A over WebRTC (16 to 29 in three runs,
  6 to 29 in one); the server's log has no request by B for any of them;
  every block B played had been checked against its id, the peer's by the
  library's hook and the host's by the page's block function (the
  manifest and the init block too); none was refused; B played.
- B's first segments always came from the host: they were inside the
  urgent buffer (4 seconds in the run) or asked before the peer was
  connected. THIS IS ONE LATE VIEWER BESIDE ONE EARLY ONE, ON ONE MACHINE,
  AND NOT A FORECAST of what a swarm saves.
- A SEGMENT A PEER BEGAN AND THE HOST FINISHED (seen once): the library
  asks the host for the rest with `Range`; the page's block function
  fetches the WHOLE block from the host, so that its own check covers
  every byte the host sent, and answers the part. That viewer pays the
  host for the whole block (65,535 bytes more than needed, that once).
  The alternative (pass the `Range` to the host, and rely on the
  library's check of the joined whole) costs less and is one check
  fewer; kept simple here.
- C constructed no socket and no peer connection, asked for no pass, and
  took every segment from the host.
- V: the check refused the first corrupted segment the lying peer sent
  (number 20); the library closed that peer (`validation-failed`); all
  three corrupted segments reached the player from the host with the
  right bytes; V had the whole video and went on playing. The peer was
  connected again later and gave true segments (4.1, "dropped, not
  banned").
- No page asked for any address but 127.0.0.1; every socket was the
  tracker's; no peer connection was given an ICE server.

WHAT IT DOES NOT SHOW: anything across two machines or networks (NAT,
STUN); more than two peers; a real host, session, read level or bill; the
plugin's crossing and its speed; Safari or Firefox; a phone; seeking,
pausing, a slow peer (the library's own timeouts were not exercised); the
setting turned off during play; upload.

## 10. The real page on a node (BUILT: step 2; `ui/test/real.mjs`)

The site as the package installs it (in Files), served by a psinode-rs
scratch node over https with the site's own policy, opened in headless
Chromium; the tracker is the node's own `x-swarm` over wss; the passes
are the host's own: asked of its door with a real account's session and
signed by the key in the node's vault.

WHAT STANDS IN, AND FOR WHAT. The page's `/common/common-lib.js` is
replaced by `ui/test/common-lib.mjs`, so THE PLUGIN'S PART IS PLAYED BY
THE TEST: `play`, `block` and the settings file answer from the same
fixture blocks, `swarm_pass` answers a real pass (asked of the host's
door for one of the chain's accounts by the live walk's own program), and the "vault" is a
stand-in that only makes the bytes differ. The supervisor, the vault and
the plugin's wasm are NOT in this run. What the plugin itself does
against a real host (a session, the read door, a pass, the tracker
admitting it) is shown without a browser by
`client-plugin/tests/live.rs`. The two halves meet at the plugin's
interface (`api/`), whose JSON shape the page uses as the schema test
gives it; they have not run together in one browser.

WHAT IT SHOWED (2026-12-13; 30 segments of 2 s):

- Sharing off: the whole video played from blocks the page checked; no
  `RTCPeerConnection`, no socket, the library's files never asked of the
  node, no pass asked for; each block asked of the plugin once.
- The bounds of 3.2 on the real page: 1 (a query, a bare prefix, a
  longer path, another file, a POST all go to the network untouched), 2
  (other bytes: 502 and none of them), 3 (200 or 206 of the whole checked
  block, a data content type, its length, no other header), 4 (a
  `<script src>` and an unwrapped `fetch` get the node's 404; nothing in
  a cache; no service worker).
- A plugin that lies about the fourth segment: the video stops before it
  and the page says it cannot be played.
- The setting: turning it on writes the settings file through the plugin,
  sealed; a page loaded anew reads the file.
- Sharing on, the library unmodified against the real tracker: the first
  viewer alone had all 30 from the host; the second had 19 and 22 of 30
  from the first in two runs, and the page said "You pay the host for the
  11 it sent" and "… the 8 it sent". Each viewer's one socket was
  `wss://x-swarm.<root>/v1/socket`.
- A used pass: refused by the tracker; the page asked for one more and
  the socket that opened carried the new one. An admitted socket closed:
  one more pass, and no more after it. When the player stops, the page's
  own `fetch` and `WebSocket` are back.
- A LYING PEER: a viewer whose page (the real one but for the one line
  of the check, a page that exists only in the test) held the whole
  video with one byte changed in each of its last 18 segments, and gave
  them. The next viewer's real page threw the peer's bytes away (counted
  on the player's frame, `data-refused`), asked the host for every one of
  the 18, counted none of them as a viewer's, and played on through
  them. With the check taken out of the page, or made a check of length
  only, 19 and 21 of 30 were taken from the peer and none of the 18 was
  asked of the host.
- Nothing but the scratch node was asked for anything; the policy refused
  nothing the page does.

WHAT IT DOES NOT SHOW: the supervisor, vault and plugin in a browser
(above); a guest; a paid or listed read level on the page; two machines
or networks; more than two viewers; Safari, Firefox, a phone; seeking;
the setting turned off during play; upload.

### 10.1 A host is contacted only after Home's yes (BUILT: `ui/src/app.mjs`, `real.mjs`)

A plugin's request to a host goes through the supervisor (`host::outside`),
which makes it only for a host on the person's list there; a line gets on
that list only by the person's "Allow" to Home's own question, in Home's
bar. So before the page starts a player (which is what contacts the
host), and before it shows Publish:

1. `where_kept(video)` (the record and the registry; no host contacted)
   says the host's domain;
2. `dock.hosts.allow(domain, { ask: false })` says what the dock allows
   now; nothing is shown;
3. where that is no, NO PLAYER IS STARTED. A card says where the video
   is kept and that nothing has been asked of that host, with one button.
   Home is asked (`{ ask: true }`) only inside the person's press on it;
   Home then asks in its own bar. After the yes the page draws again and
   plays. After a no it says so. (Home tells the page only yes or no, so
   the page says Home's rules instead of a reason.)

Standing alone (not in the dock) there is nobody to ask: the player is
tried and the plugin's own refusal is what the person reads.

### 10.2 Whose host a video is kept at decides whether Home asks (RULED by the owner; the page side BUILT against a mock hook)

THE OWNER'S WORDS: "you can access your own host or the host of any
producer without prompt." So, for the host a video is kept at:

| the host is | what happens |
|---|---|
| one of the viewer's own hosts | it plays; no question |
| run by a producer of the network | it plays; no question |
| any other registered host | HOME ASKS FIRST |
| not a registered host | no player; nothing is asked (as before) |

WHAT HOME'S QUESTION MUST SAY for another registered host, and what the
page already says BEFORE its button (`REACH.other`): this is not your
host and is not run by a producer; if you allow it, IT SEES YOUR NETWORK
ADDRESS AND YOUR ACCOUNT, AND YOU PAY IT for what you watch from it.

WHO IS A PRODUCER is read from the Producers service's set IN FORCE (the
producers that sign blocks now, not candidates and not a set that is
only scheduled): a producer already sees every account's transactions
and is already paid by the network, which is why no question is put for
one. A host counts as a producer's when the account that registered it
is in that set.

WHOSE CHANGE THIS IS. Today Home puts its question only for a host on
the account's own list and answers no, drawing nothing, for any other
(`not-your-host`). Making it answer yes for a producer's host and ASK
for another registered host is HOME'S change, in the Hosts follow-up
after landing; nothing here changes Home or the supervisor, and nothing
here is built against Home's handler.

WHAT PSITUBE DOES (BUILT, `ui/src/app.mjs`): the gate of 10.1 is
unchanged in shape. `kept(video)` answers the host with its `kind`
(`own`, `producer`, `other`; absent where it is not known);
`mayReach(domain)` is the dock's answer NOW. Where the dock says yes
(own, producer) the player starts with no card and no question. Where
it says no, the card names the host, and for `other` says what a yes
means before the button whose press lets Home ask. The page never
decides by itself that a host is a producer's and may be contacted: it
only words the card by `kind`; the yes is the dock's.

NOT BUILT: the real `kind` (the plugin's `where_kept` does not say it
yet: it needs the Producers query, and is worth building only together
with Home's change, so that the page's words and Home's answer cannot
disagree), and Home's change itself. The mock's `?kind=` stands for
both. The walk under the dock (10.3) still shows a viewer and a channel
WHO SHARE A HOST.

PLANTED AND CAUGHT (page walk, 4): what a yes to another host means is
not said; it is said after the button; it is said of every host; a
producer's host is put to the question.

### 10.3 The page under the dock (BUILT: `ui/test/dock.mjs`; pictures in `forum-build/psitube/shots/real`)

THE REAL PAGE, FRAMED BY HOME, WITH THE REAL SUPERVISOR, VAULT AND PLUGIN
(its wasm), on the psinode-rs scratch node, headless. Two accounts, each
in a browser profile of its own:

1. the first signs up (the invite page, the vault, a passkey), presses
   "Publish my older key roots" in Home's account panel, opens PsiTube in
   Home; the page reads the videos through its plugin;
2. on Publish the plugin names the account's host; the page shows the
   card and NOTHING HAS BEEN SENT TO THE HOST; a press on its button and
   Home asks in its bar ("Let PsiTube keep and read your files at
   psitube.localhost? Registered as a host by hosta."), still nothing
   sent; a press on Home's "Allow";
3. the 32 prepared files go through the page's own file input and the
   plugin's `upload_block` / `upload_adopt` to the host (40 requests,
   every one `POST /v1/as` to `x-files`), then `publish`: one
   transaction, signed with no question (the supervisor added the key
   roots' `publishaccount` to it);
4. the video plays from the host alone, 30 of 30 segments, no socket to
   the tracker;
5. sharing is turned on: Home asks once for the write to the account's
   files ("@psitube wants to keep files in your files … up to 214 bytes
   … only its own folder, apps/psitube"), a press on its yes, the sealed
   file is written; the first account then plays with sharing on, at
   `wss://x-swarm.<root>/v1/socket`, admitted by a pass the plugin asked
   of the host;
6. the second account signs up, sees the video, gets the same card and
   the same question from Home, plays it from the host (30 of 30, "You
   pay the host for what you watch from it."), turns sharing on, and
   plays again: "24 of 30 segments came from other viewers", "You pay
   the host for the 6 it sent." No peer's segment failed the check.
   Nothing but the scratch node was asked for anything.

WHAT THIS RUN CANNOT DRIVE, AND WHAT STANDS IN (each said in the walk's
header too):

- THE PASSKEY is the browser debugger's virtual authenticator (with
  PRF). No platform authenticator, no person's touch, no OS dialog.
- THE ACCOUNT'S OWN LIST OF HOSTS has no page yet and a passkey account
  cannot sign from a script: as in the Hosts walk, the registry is asked
  about a TWIN account of the same length, made by the command-line
  tool, which lists `hosta`. Both people's twins list the same host
  (10.2). The supervisor's list of outside hosts is written by Home's
  own question, not by the walk.
- THE HOST'S PORT: the browser is told `x-files.<name>:443` is the
  scratch node.
- SharedWorker is hidden, so that the supervisor's requests to the host
  are seen (that is how "nothing sent before the yes" is known).
- THE NODE'S `/common/common-lib.js` IS THIS BRANCH'S, PUT THERE BY HAND.
  PsiTube's page bundles no library: it loads the node's. `dock.hosts`
  (how a page asks Home about a host) exists only on the Hosts branch,
  which this branch has merged; head's CommonApi cannot have it until
  Hosts lands, and with head's the page cannot ask Home at all. So the
  walk's node has the landing CommonApi.psi with the three library
  files built from this tree (`notes/common-api.sh`). THIS STAND-IN GOES
  AWAY WHEN HOSTS IS ON HEAD.
- Both browsers are on one machine: WebRTC over loopback, no NAT, no
  STUN. Chromium only. 1280 and 600 px wide, light and dark.

FOUND BY THIS WALK (and fixed): the real library carries a plugin's bytes
as hex IN CAPITALS and the page read small letters only, so under the
dock no block was taken, while the walk of section 10 passed because its
stand-in answered in small letters (it answers in capitals now, and
fails with the fault planted again); the player said only
"fragLoadError" (it now says why the block did not come).

NOT SHOWN: a guest; a video at a host that is not the viewer's (10.2);
levels 1 and 3 from the page; a refusal by Home pressed live; more than
two viewers; Safari, Firefox, a phone; the terminal view publishing.
HOME'S QUESTION IS WORDED FOR FILES ("keep and read your files at …"):
for somebody who only wants to watch a video it says more than is asked
of them. The wording is Home's.

