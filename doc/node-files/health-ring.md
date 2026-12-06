# Health record, ring file and stream (gofractally/psibase#2396, #2400)

Format version 1. Both nodes (C++ and Rust) write the same bytes and serve
the same routes. The Rust node is the reference: this document says what
`rust/node/psinode-native/src/health/` does, and the files in
`doc/node-files/vectors/health/` are checked against that code by
`rust/node/psinode-native/tests/health_vectors.rs`.

Everything is little-endian. Nothing here is consensus, nothing reads a
segment's data, and nothing takes a lock a writer takes.

## The ring file

`<node directory>/health.ring`, where the node directory is the one given on
the command line (the one that holds `config`). Size 4096 + capacity * 384
bytes. A new file is made with that length and only its header written: the
file is sparse, and a record's block exists once the record is written (a
node that has run for a minute uses about 48 KiB).

The capacity is the node's **span**, the option `health-span` (command
line and config file): the number of seconds of records the node keeps.

| `health-span` | file | |
|---|---|---|
| 604800 | 232,247,296 bytes (221.5 MiB) | a week: the default and the most |
| 86400 | 33,181,696 bytes (31.6 MiB) | a day |
| 120 | 50,176 bytes | |
| 60 | 27,136 bytes | the least |
| 0 | no file | the node keeps no record (see "The setting") |

The value is a whole number of seconds, digits only (no unit). Anything
else, and a number that is not 0 and not 60 to 604800, ends the start with
`health-span is <value>: it is a number of seconds, 60 to 604800 (a week),
or 0 for no health record. The node does not start`. The option is read
when the node starts; it is not part of the host configuration
(`/native/admin/config`), and a line `health-span = ...` in the config
file stays when the node rewrites the file.

Header, 4096 bytes:

| offset | size | field |
|---|---|---|
| 0 | 8 | magic, the bytes `psihlth1` |
| 8 | 2 | version = 1 |
| 10 | 2 | record size = 384 |
| 12 | 4 | header size = 4096 |
| 16 | 4 | capacity, records: the span of the node that made the file; not 0 |
| 20 | 4 | interval = 1000 ms |
| 24 | 8 | created, unix seconds (when the file was made) |
| 32 | 1 | written as 1, not read (in the first form of the format it was the recorder's setting, which is now the node's configuration: a node whose record is off has no file) |
| 33 | 4063 | zero |

Opening. A file is this format's if the magic, the version, the record
size, the header size and the interval are the values above, the capacity
is not 0 and the file's length is header size + capacity * record size.
`created` and the byte at offset 32 are not judged. Any other file is
renamed to `health.ring.bad-<unix seconds now>` in the same directory and a
new file is made; the node logs both names and the reason.

Another span. A ring whose capacity is not the node's span is made anew
when the node opens it (at its start), longer or shorter:

* A **record** of the old ring is what lies in a slot with a right check, a
  time that is not 0, and time mod old capacity = that slot. Everything
  else is skipped.
* `n` is the greatest time of a record in the old ring. The records with
  time > `n` - new capacity are kept (the new span counted back from the
  newest record, whenever that was); the others are dropped. A ring made
  longer keeps every record unless one is older than the new span. No two
  kept records have the same slot.
* Each kept record is written, unchanged, to slot time mod new capacity.
  The new header is the old one with the new capacity: `created` stays.
* The new ring is written whole to `health.ring.resize` in the same
  directory (sparse, without fsync) and then renamed to `health.ring`. A
  node that stops in between leaves the old ring or the new one, never a
  mix; a `health.ring.resize` that is found at a start is what such a stop
  left, and is removed before anything is opened.

The node logs the old and the new capacity and how many records were
kept. A ring without a record gives an empty ring of the new capacity.

Slots. The record of unix second `t` lies at byte 4096 + (t mod capacity) *
384. **A slot holds the record of second `t` only if the record in it has
time = `t` and a right check.** Anything else in the slot (zeros, a record
of a week before, a torn write) means there is no record of `t`. A slot
whose time is 0 is empty.

Writing. One writer, the node's sampler thread, with one positioned write
of 384 bytes per record. No fsync: the last second before a power loss may
be lost. Readers use positioned reads on the same file and take no lock; a
reader that meets a record half written sees a wrong check.

The example file has capacity 16 (`ring-small.bin`): the same header with
16 at offset 16, and length 4096 + 16 * 384. A node's capacity is never
under 60.

## The record, 384 bytes

| offset | size | field | unit / meaning |
|---|---|---|---|
| 0 | 8 | time | unix seconds; 0 = empty |
| 8 | 4 | seq | records written since the node started, counted from 0, wrapping |
| 12 | 2 | flags | see below |
| 14 | 2 | check | see below |
| **chain** | | | |
| 16 | 4 | head block | number |
| 20 | 4 | blocks applied | in this second (validated or produced by this node), saturating |
| 24 | 4 | transactions applied | in this second: transactions of those blocks, saturating |
| 28 | 4 | head block time | unix seconds |
| 32 | 4 | worst block | longest apply time of one block in this second, microseconds, saturating; 0 if none |
| 36 | 4 | worst block number | 0 if none |
| 40 | 4 | largest block | bytes of the largest block applied in this second (the signed block as stored), saturating; 0 if none |
| 44 | 4 | irreversible block | number |
| 48 | 2 | peers | connected, saturating |
| 50 | 2 | http connections | open, WebSockets included, saturating |
| 52 | 4 | websockets | open: those of the node's socket set (peer connections included) plus the subscribers of the health stream |
| 56 | 4 | requests | answered in this second, saturating |
| 60 | 4 | request time | sum of handling time in this second, microseconds, saturating: from a request being read whole to its reply (or its hand-over to a WebSocket) being ready, wherever it ran |
| **process** | | | |
| 64 | 8 | memory: database | bytes resident |
| 72 | 8 | memory: code | |
| 80 | 8 | memory: data | |
| 88 | 8 | memory: wasm memory | |
| 96 | 8 | memory: wasm code | |
| 104 | 8 | memory: unclassified | |
| 112 | 4 | cpu user | microseconds of processor time used by the process in this second, saturating |
| 116 | 4 | cpu system | |
| 120 | 2 | threads | of the process, saturating |
| 122 | 2 | zero | |
| 124 | 4 | major page faults | in this second, saturating |
| **disk and machine** | | | |
| 128 | 8 | volume size | bytes, the volume the store's directory is on |
| 136 | 8 | volume free | bytes available to the node (not to the superuser) |
| 144 | 4 | read | bytes the process read from storage in this second, saturating |
| 148 | 4 | written | bytes the process wrote in this second, saturating |
| 152 | 4 | machine memory | MiB total |
| 156 | 4 | machine memory free | MiB available |
| 160 | 2 | load | 1-minute load average times 100, rounded down, saturating |
| 162 | 2 | cpus | processors the process may use |
| 164 | 4 | zero | |
| **store** | | | |
| 168 | 8 | store size | bytes of the segment file as mapped |
| 176 | 8 | store limit | bytes; 0 = none known (limit kind 0) |
| 184 | 1 | limit kind | 0 none, 1 configured size, 2 disk space |
| 185 | 1 | cannot grow | 1 if the store's last attempt to grow was refused |
| 186 | 1 | compactor | 1 running |
| 187 | 1 | prior shutdown | 0 clean, 1 process stopped, 2 system stopped, 255 unknown; constant for a run |
| 188 | 2 | sessions | live, the compactor's included |
| 190 | 2 | recycled queue | depth (capacity 1024) |
| 192 | 4 | segments | total in the file |
| 196 | 4 | segments free | |
| 200 | 4 | segments active | being written |
| 204 | 4 | segments read-only | read-only and not pending |
| 208 | 4 | segments pending | emptied, waiting for readers |
| 212 | 4 | segments queued | |
| 216 | 4 | segments pinned | |
| 220 | 4 | segments compactable | read-only with freed space at or over the compactor's threshold |
| 224 | 8 | reclaimable | bytes freed in segments that are not free |
| 232 | 4 | oldest reader lag | positions of the recycle queue behind its end; 0 = no reader behind |
| 236 | 4 | compactor heartbeat age | milliseconds since the compactor last said it was alive, saturating; 0 if it never did |
| 240 | 4 | store written | bytes synced by all sessions in this second, saturating |
| 244 | 2 | mlock failures | in this second, saturating |
| 246 | 2 | control-block zones | allocated, saturating |
| 248 | 4 | cache difficulty | the high 32 bits of the store's 64-bit promotion threshold |
| 252 | 4 | store compacted | bytes the store's compactor copied in this second (the difference of the store's `compactor_bytes_copied`), saturating. These bytes are in store written too, once they are synced |
| **store operations** | | | each a u32: operations of that kind by all sessions in this second, saturating |
| 256 | 4 | cursor get | |
| 260 | 4 | cursor find | |
| 264 | 4 | cursor lower bound | |
| 268 | 4 | cursor upper bound | |
| 272 | 4 | cursor seek | |
| 276 | 4 | cursor next | |
| 280 | 4 | cursor prev | |
| 284 | 4 | cursor value | |
| 288 | 4 | cursor value size | |
| 292 | 4 | cursor count keys | |
| 296 | 4 | cursor key info | |
| 300 | 4 | transaction get | |
| 304 | 4 | transaction lower bound | |
| 308 | 4 | transaction upper bound | |
| 312 | 4 | transaction insert | |
| 316 | 4 | transaction update | |
| 320 | 4 | transaction upsert | |
| 324 | 4 | transaction upsert sorted | |
| 328 | 4 | transaction remove | |
| 332 | 4 | transaction remove range (any) | |
| 336 | 4 | transaction remove range (counted) | |
| 340 | 4 | tree upsert | |
| 344 | 4 | tree remove | |
| 348 | 4 | tree remove range (any) | |
| 352 | 4 | tree remove range (counted) | |
| 356 | 28 | zero | |

"Saturating": a value that does not fit its field is the field's largest
value. The names used in the example files for these fields are in
`records.json`, member `layout`, with each field's offset, size and
reduction rule.

### The check

The u16 at offset 14 is **the sum of the record's other 382 bytes (bytes 0
to 13 and bytes 16 to 383), each taken as an unsigned 8-bit number, modulo
65536**. It is computed after every other field is in place. A record whose
stored check is not that sum is treated as an empty slot. (The sum of 382
bytes can reach 97,410, so the modulo matters: 382 bytes of 255 give
31,874.)

### Flags

| bit | set when |
|---|---|
| 0 | this is the first record after the node (the sampler) started |
| 1 | the clock went back before this record: the sampler saw the system clock show an earlier time than at its previous look, or the record's time is not after the previous record's. Never set together with a first record |
| 2 | the node has no chain yet (the head block's id is all zero); head block, head block time and irreversible block are then what the node holds: both nodes number their empty head 1 and hold 1 as the irreversible block, with head block time 0 (the example file's first record has 0 in all three: its samples are made up) |
| 3 | the six memory figures could not be measured: they are 0 |
| 4 | the process's read and written bytes are not available: both are 0 |
| 5 | a machine figure could not be read; the ones that could not (volume size and free; machine memory and free; load) are 0 |
| 6 | the store's figures are not available: offsets 168 to 355 are 0 |
| 7 | the record was interrupted before this record: the recorder was turned off or on, or the sampler rested (see "The setting") |
| 8 to 15 | zero |

### Time, and "in this second"

The sampler sleeps until the system clock shows the next whole second and
takes its sample then. The record's time is that second: **the record of
second `t` is taken at the start of `t`, and its "in this second" figures
are what happened since the previous record**, which is the second before
`t` when no sample was missed. A sampler that wakes late (at `t + 2`)
writes one record, of the second it woke in; the seconds it missed have no
record, and that record's differences cover the whole gap. The next sample
is due at the second after the one sampled.

When the clock goes back, the next record is due at the next whole second
of the new time, has flag bit 1, and overwrites whatever its slot held.

Every "in this second" figure is the difference of a total between two
samples. The first record after a start (bit 0) and the first after the
recorder was turned on or off or the sampler rested (bit 7) have no
previous sample: all their "in this second" figures are 0 (the worst and
the largest block too). The
same holds for one group alone when it had no figures at the previous
sample (the store's totals when the store's figures were not available,
the read and written bytes when they were not).

Gauges (everything that is not "in this second") are the value at the
moment of the sample.

The worst and the largest block of a second are not differences: the
thread that applies blocks keeps them for a window that the sampler ends
at each sample. A block that finishes during the few nanoseconds in which
the sampler reads them may be missing from them or be counted for the next
second; blocks applied and transactions applied are exact. For a block the
node produced itself, the apply time is the time to finish the block (its
transactions ran as they arrived and are not in it).

### Counters and threads

Each total is kept by the thread that produces it in a block of memory of
its own, aligned to 128 bytes, that no other thread writes; the thread adds
with a plain load and store. The sampler reads every block with relaxed
loads and sums them. Nothing on the path of a block or of a request takes a
lock or writes a cache line another thread writes for these figures.

### What is 0, by platform and node

| field | Linux | macOS |
|---|---|---|
| major page faults | `ru_majflt` of `getrusage(RUSAGE_SELF)` | the same call; macOS counts page-ins there. Not 0 |
| read, written | `read_bytes`, `write_bytes` of `/proc/self/io`; flag bit 4 if the file cannot be read | `ri_diskio_bytesread`, `ri_diskio_byteswritten` of `proc_pid_rusage(RUSAGE_INFO_V2)`; flag bit 4 if the call fails. Reads served from the page cache or through a mapping are not counted: read is usually 0 |
| threads | field 20 of `/proc/self/stat` | `pti_threadnum` of `proc_pidinfo(PROC_PIDTASKINFO)` |
| machine memory | `MemTotal` of `/proc/meminfo` | `hw.memsize` |
| machine memory free | `MemAvailable` of `/proc/meminfo` | (free pages + inactive pages) * page size, from `host_statistics64(HOST_VM_INFO64)`: what the system can hand out without compressing or swapping. Purgeable and file-backed active pages are not counted, so it is a low estimate |
| volume | `statvfs` of the store's directory: `f_blocks * f_frsize`, `f_bavail * f_frsize` | the same |
| load | `getloadavg` | the same |
| the six memory kinds | `Rss` of `/proc/self/smaps` by mapping | the regions of the task by kind |

The memory figures are what `GET /native/admin/perf` reports. A
measurement walks the process's mappings (6 to 50 ms with a large store),
so it is made on the sampler thread and reused for 100 times what it cost:
consecutive records repeat the same six numbers until a new measurement is
due. (A measurement that costs under 10 ms is therefore made for every
record; it is nearly all of what a sample costs. On an Apple M-series
machine the C++ node's sampler works 5 to 9 ms a record with it, and 9
microseconds for everything else.)

On the Rust node, with no flag: segments pinned and mlock failures are 0
(its store pins and locks nothing), segments queued is 0 unless a C++ node
left some, and cache difficulty is the value the store's header was made
with (the Rust store promotes nothing, so it does not change). Store
compacted is on both nodes the difference of the same figure of the store
(`compactor_bytes_copied`): what the compactor copied out of the segments
it compacted, and in the C++ store also what it promoted to the cache.
Wasm memory
and wasm code are what the engine wrapper reports. The store-operation
counts are the 25 kinds of the store's per-session counters
(`session_ops.bin`), in its order; on the Rust node at psitri 90c2badf the
kinds its engine uses are counted (a live node shows cursor get, lower
bound, upper bound, seek, next, prev, value, and transaction upsert and
remove; an exact read is a cursor get, gofractally/psibase#2402).

On the C++ node, with no flag: wasm memory and wasm code are 0 with the
wasmtime engine, which reports no spans to the node (that memory is in
unclassified); segments pinned and mlock failures are 0 (the node opens
the store with no pinned cache); segments queued is what the store keeps
prepared for its sessions (8 on a live node). The store-operation counts
are counted by the C++ engine's sessions too (a live node shows cursor
get, lower bound, upper bound, next, prev, value, and transaction upsert
and remove; an exact read is a cursor get, gofractally/psibase#2402). On
macOS `written` stays 0 as `read` does while the store writes
through its mapping.

Segment ages (the stream's type 3) are measured on the store's clock,
which is the machine's monotonic clock in milliseconds (`CLOCK_MONOTONIC`
on Linux, `CLOCK_MONOTONIC_RAW` on macOS; `steady_clock` in the C++
store). It starts again when the machine restarts: a stamp written before
a restart can be ahead of the clock, and an age computed from an older one
is meaningless. See the rule under type 3.

Not in the record because nothing keeps them: when the compactor last
finished a pass, the bytes it reclaimed, the time of the last sync.

## The stream

WebSocket: `GET /native/admin/health/stream` on the admin host. It is an
admin request: it goes through the node's HTTP service like every
`/native/admin` target, so the admin rules decide, and an upgrade with an
`Origin` header that is `null` or not the request's own host is refused
with 400. A request without the WebSocket upgrade gets 400.

Binary messages only, one frame each, the first byte the type:

| type | body |
|---|---|
| 1 record | 384 bytes: the record just written, or, on a node whose record is off, the record just made (it is written nowhere). One a second |
| 2 backfill | u32 count, then count records, oldest first: every record the ring holds of the 300 seconds (or of its capacity, if that is less) up to and including the current one (empty slots and wrong checks skipped); count 0 when the node holds no ring. Sent once, first |
| 3 segments | u32 unix seconds, u32 count, then count entries of 8 bytes, in the order of the segments in the file. Entry: u32 = (flags & 63) \| (freed bytes / 64, rounded down) << 6, flags being 1 read-only, 2 pinned, 4 active, 8 pending, 16 free, 32 queued; u32 = age in whole seconds |
| 4 notice | UTF-8 text |

The age of a segment is (store clock now, ms - the segment's age stamp, ms)
/ 1000 rounded down, at most 4294967295; it is 0 when the stamp is 0 or is
ahead of the clock.

Order after a connect: the backfill; then, if the store's figures are
available, the segments; then the notice if there is one to give; then a
type 1 each second, whether the record is on or off.

Segments are sent again to every subscriber at a sample when at least 10
seconds have passed since they were last sent to every subscriber and they
have changed: another number of segments, or another first word (flags and
freed) of any segment. Ages alone do not count as a change. The first
sample that has a subscriber after the node started sends them once more.

Notices:

* `recorder off`, exactly: sent to every subscriber when the recorder is
  turned off, and after the backfill and the segments to one who connects
  while the record is off (turned off, or a span of 0). The records go on
  all the same; they are not kept. There is no notice when it is turned on
  (the first record then has flag bit 7).
* `write error: ` followed by the system's words for the failure, in the
  form `<the error's text> (os error <its number>)`, for example
  `write error: No space left on device (os error 28)`: the record could
  not be written to the ring. (The text is `strerror`'s; the form is what
  the Rust node's error type prints, and the C++ node writes the same.) Sent once per distinct failure
  (not every second) and to one who connects while the failure lasts. The
  record is still sent as type 1.

A client that does not keep up is closed, not waited for. The rule is
about the node's own queue for the client: when frames already wait in it
and nothing has been written to the connection for 5 seconds, or more than
4 MiB wait in it, the next frame is not queued, what waits is dropped and
the connection is closed with code 1008 and the reason `too slow`.

Frames wait in the node only once the kernel takes no more for the
connection, so how soon a client that has stopped reading is closed
depends on the socket buffers: the node's send buffer
(`connection-send-buffer`, 65536 by default, which Linux doubles) and, on
TCP, the client's receive buffer, which a Linux client grows to megabytes.
A backfill that does not fit closes such a client within seconds; at one
record a second a client that stopped reading after its backfill can stay
subscribed for a long time. Until then its frames are in the kernel's
buffers, not in the node's memory, and the sampler never waits for it.
There is no ping: a client that has gone away without closing is noticed
by the failed write.

Messages a client sends are ignored.

## A range

`GET /native/admin/health/range?from=<unix s>&to=<unix s>&points=<1..2000>`

The three parameters are required, each once, each decimal digits only. A
request that is refused gets 400 and one of these texts as the body:
`from must be less than to` (from >= to), `points must be 1 to 2000`,
`from, to and points are required`, `<name> must be a whole number`,
`<name> is given twice`, `Unknown parameter <name>`.

The stream and a range are `GET` only (405 for another method), and
another name under `/native/admin/health/` gets 404.

A range wider than the node's span is clipped to its last span of seconds:
from = to - span (the span is the ring's capacity whenever the node holds
a ring; on a node whose span is 0 a range is clipped to 604800 seconds).
Then:

* bucket length = max(1, ceil((to - from) / points));
* number of buckets = ceil((to - from) / bucket length), which is at most
  `points`;
* bucket i covers the seconds [from + i * length, from + (i + 1) * length),
  whole: the last bucket may reach past `to` by up to length - 1 seconds
  and takes the records that lie there.

Answer, `application/octet-stream`: u64 the first bucket's start (the
clipped `from`), u32 bucket length in seconds, u32 number of buckets; then
per bucket u32 records present, u32 zero, and three records of 384 bytes:
minimum, maximum, mean. A bucket is 1160 bytes.

Per field, over the records present in the bucket, in the order of their
time:

| fields | minimum | maximum | mean |
|---|---|---|---|
| time | the bucket's start | the same | the same |
| seq, head block, head block time, irreversible block, worst block number | the first record's value | the last record's | the last record's |
| flags | AND of all | OR of all | OR of all |
| limit kind, cannot grow, compactor, prior shutdown | the last record's | the same | the same |
| the reserved (zero) fields | 0 | 0 | 0 |
| check | recomputed for each of the three records | | |
| every other field | the least value | the greatest | the sum divided by the number of records, rounded down |

(The worst block number in the maximum record is the last record's, not
the number of the block with the greatest time.) The mean of a figure that
is 0 or 1 in most seconds is often 0: multiply by the count for a total
only if the remainder does not matter.

A bucket with no records has count 0 and three records of 384 zero bytes
(time 0, check 0). That is the answer for seconds the ring no longer or
never held (older than the span, before a resize dropped them, before the
recorder was turned on), and for every bucket on a node that holds no
ring.

## The setting

Whether the node keeps the record is two things:

* the span, `health-span`: 0 is "no record", for as long as the node runs;
* the recorder, `health-recorder` (command line and config file, `on` or
  `off`, on by default): the setting the route below changes while the
  node runs.

**The record is on when the span is not 0 and the recorder is on.
Otherwise it is off, and off means no file**: the node removes
`health.ring` (and a `health.ring.resize`, if one was left), by those two
names, and holds no ring. Files put aside as `health.ring.bad-...` are not
touched.

`GET /native/admin/health/recorder` answers `{"enabled":true}` or
`{"enabled":false}` (`application/json`): whether the record is on. It is
`false` on a node whose span is 0.

`PUT` with `Content-Type: application/json` and a body that is a JSON
object with the one member `enabled`, a boolean, changes the recorder; 415
without the content type, 400 for any other body, 405 for another method.
The answer (200, `application/json`, no spaces, members in this order):

| request | state before | answer | what happens |
|---|---|---|---|
| `{"enabled":false}` | on | `{"enabled":false,"removed":true}` | the ring file is removed: the records it held are gone |
| `{"enabled":false}` | off | `{"enabled":false}` | nothing |
| `{"enabled":true}` | off, span not 0 | `{"enabled":true}` | a new, empty ring of the span is made |
| `{"enabled":true}` | on | `{"enabled":true}` | nothing |
| `{"enabled":true}` | span 0 | 409, the text `health-span is 0: this node keeps no health record` | nothing |

Turning the recorder off is destructive and is not asked twice: a week of
records is removed with the file. The file is removed, or made, by the
sampler thread a moment after the answer (the answer does not wait for
it). Off and on again in quick succession is still a ring removed and a
new one made.

Where the setting is kept. Every `PUT` that is answered with 200 writes
`health-recorder = on` or `health-recorder = off` to the node's config
file (`<node directory>/config`), leaving every other line as it is, the
way the node's keys are written there; a node reads it at its start like
any other option, so the setting holds across restarts. (An option given
on the command line takes precedence over the file's, as for every
option.) The line is not part of the host configuration
(`/native/admin/config`) and stays when the node rewrites the file. If the
config file cannot be written the setting is applied all the same and
holds until the node stops; the answer then ends with one more member,
`"persisted":false` (`{"enabled":false,"removed":true,"persisted":false}`),
and the node logs a warning.

At a start with the record off the node removes a `health.ring` it finds.
With the record on it opens the ring as "The ring file" says.

Off, the stream still works, from memory: while the stream has a
subscriber the sampler takes its sample each second and sends the record
(type 1), which is written nowhere; backfills are empty and ranges answer
with buckets without records. With the record off and no subscriber the
sampler rests: nothing is sampled. The first record after the recorder was
turned on or off, and the first after a rest, has flag bit 7 and no
differences.

## The constants and the store's sizes

`GET /native/admin/health/info` answers (`application/json`) one object,
these members in this order with no spaces, every number a JSON number:

```
{"version":1,"recordSize":384,"capacity":604800,"segmentSize":33554432,"compactThreshold":16777216,"compactThresholdPinned":4194304,"enabled":true}
```

and, only on a node whose recorder was turned off while its span is not 0,
an eighth member, `span`:

```
{"version":1,"recordSize":384,"capacity":0,"segmentSize":33554432,"compactThreshold":16777216,"compactThresholdPinned":4194304,"enabled":false,"span":86400}
```

| member | meaning |
|---|---|
| `version`, `recordSize` | the format's: its version, bytes of a record |
| `capacity` | records the node's ring holds: the node's span, or 0 when the record is off and the node holds no ring |
| `segmentSize` | bytes of one segment of the store |
| `compactThreshold` | freed bytes from which a read-only segment that is not pinned is one the compactor would take (what "segments compactable" counts) |
| `compactThresholdPinned` | the same for a pinned segment |
| `enabled` | whether the record is on, as `/native/admin/health/recorder` gives it |
| `span` | the node's `health-span`, given only when it is not `capacity`: the ring that turning the recorder on would make. (When the record is on the span is the capacity; when the span is 0 both are 0.) |

The three sizes are the store's own, read from it when the node starts:
the segment size is psitri's constant (`sal::segment_size`, 32 MiB), and
the thresholds are the two of the open store's runtime configuration
(`compact_unpinned_unused_threshold_mb`, 16, and
`compact_pinned_unused_threshold_mb`, 4, as bytes). A reader of the
records and of the segments frame takes them from here and assumes none.
(Neither node pins segments, so every segment is judged by
`compactThreshold`; the Rust store applies that one threshold to all.)

`GET` only (405 for another method). 503 with the text `The store's sizes
are not known` if the node had no open store to ask when it started.

## Example files

`doc/node-files/vectors/health/`:

* `ring-small.bin`: a ring of capacity 16 whose slot 0 is second
  1800000000. It holds records of seconds 1800000001 to 1800000013 with:
  a first record without a chain (slot 1, flags 5), two empty slots (5: the
  sampler missed the second; 9: the recorder was off), a wrong check (7),
  a record after the recorder was off (10, flags 128), a clock-back record
  (11, flags 2), and in slot 14 a valid record of second 1799999998, which
  is not the record of second 1800000014.
* `records.json`: the header's first 40 bytes in hex, the layout (name,
  offset, size, reduction rule of every field), and for each slot its
  fields as numbers, its bytes in hex, the stored and the computed check,
  and whether it is the record of its second.
* `range.json`: six requests on that ring with their whole answers in hex
  (one bucket; four buckets; two buckets without records; a range wider
  than the ring; points that do not divide the range; more points than
  seconds), and the requests that are refused with their reasons.
* `frames.json`: a frame of each type in hex with its meaning; for the
  segments frame the inputs (flags, freed bytes, age stamp, the clock).
* `info.json`: answers of `/native/admin/health/info` for given sizes,
  capacity, setting and span, each with its whole body.
* `resize.json`, `ring-resized-8.bin`, `ring-resized-40.bin`: what a node
  whose span is 8 or 40 makes of `ring-small.bin` (the whole new file), the
  number of records kept, and their slots and times. With 8 the six
  records of seconds 1800000006 to 1800000013 are kept (the newest is of
  1800000013); with 40 all eleven, the one of the lap before too; the
  wrong check is in neither.
