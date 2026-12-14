# PsiTube is pinned (2026-12-13)

The owner put a pin in PsiTube: his priority is elsewhere, and the page as
built is not what he wants a viewer to see. This file is what was learned,
what he said, and what to do first when it is picked up. `DESIGN.md` has
the detail and the numbers; this is the short form.

## 1. Lessons learned

### About the platform (what made a video app hard)

- ONE SEGMENT IS ONE BLOCK, AND WHY. A client plugin's request to a host
  is capped at 1 MiB an exchange (`OUTSIDE_CAP`,
  `rust/psibase_client_plugin/src/host.rs:747`;
  `Supervisor/ui/src/host/outside.ts:20,22`), so x-files takes blocks of
  at most 1,040,000 bytes through a plugin. PsiTube made each HLS segment
  one block. Everything a video has between two key frames must then fit
  1 MB: about 8 Mbit/s with a key frame a second. A 16 Mbit/s 1080p phone
  file is refused. The limit is the plugin envelope, not the store.
- THE PLUGIN CHANNEL IS SLOW FOR BYTES. Measured under the dock: 1 MB
  writes 5.8 MB/s (9.5 with eight at once), reads 9.6 MB/s; the browser's
  own fetch of files of like size is 7 to 35 times faster
  (`board/pages/social-plugin-channel-throughput.md`). The page's heap
  rose from 75 MB to 428 MB.
- WHAT THE CALL PATH REALLY IS (mapped with file:line in
  `forum-build/psitube/notes/plugin-call-path.md`, 28 hops): page, dock,
  supervisor frame, SharedWorker; in the worker a broker (wasm) turns the
  call's JSON into pssz by the plugin's schema and hands it to the plugin
  (plain wasm). The plugin's request to a host leaves as JSON with a hex
  body again, through the worker, the frame and a child frame
  (`/outside.html`) that calls `fetch`; the answer comes back the same
  way. So a block is hex text four times over, the result JSON is parsed
  twice, and no postMessage on the path uses a transfer list.
- NO SIZE BOUND ON A CALL BEFORE THE PLUGIN'S OWN. Nothing checks the
  length of a call's arguments in common-lib
  (`messaging/client-plugin.ts:261-265`, types only), the supervisor frame
  (`host/frame.ts`) or the worker (`host/remote.ts`); the first bound is
  the method's own (`PsiTube/client-plugin/src/lib.rs:420`). A hostile
  page can make the supervisor parse any amount. For psibase-ea.
- A BROWSER CANNOT FETCH PRIVATE MEDIA ITSELF. The host wants
  `Authorization` (or the plugin's envelope); a media element sends no
  such header, and the token is held by the account's client only. So
  every byte of a video that is not public goes through the plugin
  channel above. (The owner's later model, one HttpOnly cookie for the
  network's domain, is on hold; nothing was built toward it.)
- A FILE IS AT MOST 1,024 BLOCKS (`files::MAX_PARTS`; XFILES.md 310):
  about 1 GiB. A long video cannot be one file.
- ONE ANSWER CANNOT SPAN BLOCKS. The node sends one stretch of one stored
  file per answer (`X-Psibase-Send-File: <file>;<offset>;<length>`,
  XFILES.md 3811), so a ranged read ends at the end of the block it began
  in and the reader asks again. rust-d9 is building a list form (local
  branch `claude/send-file-list`); x-files' ranges across blocks wait for
  it.
- THE REPOSITORY COMMITS NO YARN CACHE. `.caches` and `/.yarn` are
  ignored; the build runs a plain `yarn` (`web-apps.cmake` 30-44); CI
  restores `.caches`. A new package (mp4box here) needs one install with
  the network, or a cache that has it. "Yarn offline" holds only after
  that.
- BROWSERS AND A VIDEO HELD SIDEWAYS. Chromium and Firefox turn the
  pictures as the file says; WebKit turns nothing (and states no size
  until the first picture). The page now turns it where the browser does
  not, found by asking the browser with a tiny clip, not by its name.
- A GROUP OF PICTURES IN SEVERAL SEGMENTS DOES NOT WORK (built, off,
  `SPAN`). hls.js never goes back for the segment with the key frame, so
  a seek lands at the next key frame in all three browsers, and Firefox
  drops the rest of the first group even from the start.
- WHAT SHARING BETWEEN VIEWERS NEEDED: a tracker on the network's own
  nodes (`packages/local/XSwarm`), a pass signed by the host for the
  account and the video, one pass a socket (so the page asks again when
  the socket drops), no outside STUN/TURN/tracker, and the sharing
  library named by the manifest's id, not by addresses. It works in
  Chromium, Firefox and WebKit on one machine. Two networks: not tried.
- HOME DECIDES WHICH HOSTS AN APP MAY CONTACT. The page must not start a
  player before Home's yes; own and producers' hosts need no question.
  The page side is built against a mock of the cross-host rule.
- TESTS NEED ffmpeg AND ffprobe ON THE MACHINE (fixtures are made, not
  stored). Without them the walks now say FAILED TO RUN and exit 3.

### About the app (what worked)

- THE CUTTER RE-CUTS, NEVER ENCODES: an ordinary H.264/AAC MP4 or MOV is
  cut at its own key frames in a worker, fast, with ffprobe reading the
  same packets from the cut as from the file. What it cannot take is
  refused in words before anything is stored.
- THE FILE IS NOT TRUSTED: the library (mp4box) sees only the index,
  after the page's own bounded check of every length; a watchdog ends a
  thread that stops answering; 600 damaged files, files cut short and
  hand-patched fields are in the tests.
- EVERY BLOCK IS CHECKED AGAINST ITS ID before it is played, whoever sent
  it; a lying peer's bytes are thrown away and asked of the host.
- SHARING IS OPT-IN, OFF BY DEFAULT, and with it off no socket and no
  peer connection is made and the sharing library is not even loaded.
- Planted faults found real faults several times (the last one: the
  player never handed the init block to the turn check in WebKit).

## 2. The owner's criticism

Verbatim: "lets put a pin in psitube with notes on lessons learned and a
TODO on what to pick up later. The main issue I have is your mock ups
don't look enough like YouTube and are exposing implementation details
that a normal end user wouldn't want to see."

### Implementation details the page shows a viewer today

- Under the player: "14 of 30 segments came from other viewers", "All 30
  segments came from the host".
- "You pay the host for the 16 it sent.", "You pay the host for what you
  watch from it.", "Each viewer pays the host for what they take from
  it."
- "This video is kept at files.hosta.example." and the whole host
  question: "PsiTube has not been allowed to contact that host for your
  account...", "Allow PsiTube to contact <domain>", "This host is not one
  of yours and is not run by a producer of this network...".
- The sharing screen: tracker, network address, "checked against the
  video's own record", segments again.
- Publish: "A video already prepared (its manifest, its init and its
  segments)", "Keep it at <host>", "Prepared and stored 3 of 4 pieces at
  the host", "Telling the host to keep them…", "larger than 1,040,000
  bytes".
- Refusals: key frames, "one piece PsiTube stores holds at most 1.0 MB",
  "already in fragments", H.264/AAC/HEVC by name, "4,094 pieces".
- The words block, segment, host, manifest, init, piece anywhere; the
  size in pixels in the terminal view ("640x360").
- "The video cannot be played: not the block (fragLoadError)".

What it means: a viewer should see a video, its title, who made it and
what to watch next. Where bytes come from, who is paid, which host, and
why a file was refused in codec terms belong behind a details or settings
view, or in one plain sentence ("This video cannot be published from this
file. Details").

### How far the layout is from the familiar video site

No thumbnail taken from the video (a coloured tile with a letter). No
channel name with an avatar, no subscriber line. No views or age under a
title. No description fold, no comments, no like. No "up next" column
beside the player. No search, no categories, no home feed beyond a plain
grid. No player chrome of its own except where the page turns a video. No
upload progress as one bar with a thumbnail picker.

## 3. To do when picked up, in order

1. REDO THE UI, MOCK FIRST (`ui/mock`, the fast loop), to look like the
   familiar product; move every detail in section 2 to a details/settings
   view. Show it to the owner before wiring anything.
2. SEGMENTS AS FILES OF SEVERAL BLOCKS, read at the host's file door
   (`/read/<file id>`) with Range; the check becomes top block against its
   id, each part against its link. The "more than one block between two
   key frames" refusal goes. DELETE THE SPANNING OPTION (`SPAN`, `plan`'s
   fourth argument, `?span=1`, DESIGN 7.5's code) in that commit: one
   cutting rule. Decided by the coordinator.
3. OTHER CODECS AS THEY ARE: store HEVC and the like re-cut only; ask the
   browser (`MediaSource.isTypeSupported` with the init's codec string)
   and say in words when this browser cannot play it. NEVER RE-ENCODE:
   the owner dropped it ("a performance kill"). Mediabunny 1.66.5 was
   approved for one download and then dropped; NOTHING WAS FETCHED.
4. X-FILES RANGES ACROSS BLOCKS, once the node's send-file list
   (`claude/send-file-list`, rust-d9) is on head.
5. THE PLUGIN-CALL PROFILE AND BINARY PAYLOADS. psibase-ea owns
   common-lib and the Supervisor. State: branch
   `claude/plugin-binary-payloads` exists locally at 73c4d88f7e (the head
   ref it was cut from) with NO commit of mine; worktree
   `/Users/dlarimer/agents/app/plugin-binary`. No marks were written, no
   profile was run, no page `social-plugin-call-profile.md` exists. The
   path map is done (the notes file above). The constraints psibase-ea
   set for the prototype are in the coordinator's message of 2026-12-13
   (one pssz Uint8Array, transferred; no dual path; version in the
   message; bounds before unpacking; four tests with planted faults; the
   same upload and read before and after). A way to profile without
   touching their code: marks injected by the walk into every frame
   (arrival times of each message) plus a CPU profile of the SharedWorker
   over DevTools. Not tried.
6. NOT SHOWN, still: Safari itself, an iPhone, a real phone's file, two
   machines or two networks, a real network's delay.
7. HOME'S CROSS-HOST QUESTION with the real `kind` (own, producer,
   other): the page is built against a mock hook; Home's handler was the
   Hosts builder's.
8. LANDING NOTES. Tests need ffmpeg and ffprobe. The yarn cache must hold
   mp4box (one networked install). Merging this branch with head
   (73c4d88f7e) conflicts in ONE place, `Home/ui/src/main.ts`, the
   `asks:` line: head added `INVITE_APP`, this branch has `HOSTS_APP`;
   keep both. PsiTube itself never edits Home: that line came with the
   Hosts builder's branch (`claude/hosts`, commit 21c7a52a68), which this
   branch merged to have hosts to store at. Head (73c4d88f7e) has NO
   `XFiles`, `XSwarm` or `Hosts` package yet (it has `XIpfs`, as this
   branch also does): PsiTube lands only after, or with, the Hosts
   builder's store.

## 4. Exact state

- Branch `claude/psitube`, tip before this file: acb6f71948, pushed by
  the coordinator. This file's two commits are on top, NOT pushed.
- Passing at acb6f71948: unit tests 29 of 29 (`ui`, `node --test`);
  `ui/test/cut.mjs` all passed; `ui/test/page.mjs` Chromium 98, Firefox
  98, WebKit 104, none failing; `ui/test/real.mjs` (real player on the
  scratch node) Chromium 45 of 45. Firefox and WebKit ran the real walk
  at 0a2c90f5ff (43 of 43 each); not rerun after the seek step was added.
  The walk under the dock (`dock.mjs`) last ran at 8fd0b71689.
- Local only, unpushed: `claude/plugin-binary-payloads` (no commits of
  mine); `scratch/binary-with-psitube` (a trial merge of this branch onto
  head, 6c2591530f; its worktree was removed, the label is left).
- Evidence and scratch: `/Users/dlarimer/agents/app/forum-build/psitube/`
  (`notes/` scripts, `mutate/` planted faults and their results,
  `fixture/` video files and blocks, `shots*/` pictures, `fetched/` the
  mp4box download, walk outputs `*.txt`). The scratch chains and fresh
  clones were deleted at the pin; `notes/node-rv-up.sh` and
  `psitube-live.sh` make a chain again.
- Playwright: the page walks in Firefox and WebKit need a playwright-core
  that names the cached builds (1.65.1; one is at
  `/Users/dlarimer/agents/social/demo/e2e/node_modules/playwright-core`).
