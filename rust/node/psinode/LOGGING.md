# The node's log: the contract

What `psinode-rs` logs, to where, and what of that is the same as the C++
`psinode`. The C++ is `libraries/psibase/native/src/log.cpp` (Boost.Log
1.90 underneath; the file logger is Boost's `text_file_backend`),
`LogQueue.hpp`, `LogSocket.cpp` and `libraries/psibase_http/
websocket_log_session.*`; the operator's documentation is
`doc/src/run-infrastructure/administration/logging.md`. The Rust is
`psinode-config/src/log/` (records, filters, formats, configuration, the
file logger, the stream's source side, the core) and `psinode/src/
logging.rs` (the node's records). Tracking: gofractally/psibase#2389, gap 6.

Where the Rust node differs from the C++ on purpose, the line starts with
**Differs**. Where something is not done, with **Open**.

## 1. Loggers

A node has any number of loggers. Each is a section `[logger.<name>]` of the
config file, or a member `<name>` of the `loggers` object of the host
configuration JSON (what x-admin reads and writes). With no logger nothing
is logged.

| Key | Meaning |
|---|---|
| `type` | `console`, `file`, `local` or `pipe`. Anything else, or no type, is a console logger (the C++ never refuses a type) |
| `filter` | which records (section 3). Absent: every record. Present and empty: refused, "Unknown attribute " |
| `format` | the text of a record (section 4). Absent: the message alone |

### `console`

Standard error, flushed after every record. No keys.

### `file`

| Key | Meaning |
|---|---|
| `filename` | the file being written; may be a pattern. Relative to the database directory |
| `target` | the name a file gets when it is rotated; may be a pattern. Its directory is where rotated files are kept |
| `rotationSize` | rotate before a record that would take the file past this many bytes |
| `rotationTime` | rotate at these times (below) |
| `maxFiles` | the most rotated files kept |
| `maxSize` | the most bytes of rotated files kept |
| `flush` | write every record at once (default `true`); `false` buffers |

In the config file `rotationSize` and `maxSize` take units (`16 MiB`, `1
GB`; `KiB MiB GiB TiB PiB EiB`, `KB MB GB TB PB EB`, `B`) and `flush` takes
`true yes on 1` / `false no off 0`; in JSON they are a number of bytes and a
boolean. Rotation and deletion each happen when any of their conditions is
met. Section 5 has the rules.

### `local`

One datagram per record to a unix socket. Key: `path` (relative to the
database directory). With `format = {Syslog:glibc}{Message}` and `path =
/dev/log` this is syslog. The record is sent as formatted, no newline added.

### `pipe`

The records, as formatted and with nothing added, to the standard input of
`/bin/sh -c <command>`, run in the database directory. Key: `command`. The
format must do its own framing (`{FrameDec:...}`, or end in `\n`). A
command that exits is not started again (C++: the same). `command` is not
in the JSON configuration the node gives out (C++: the same; so a pipe
logger read back through the admin API and sent again is refused, "Missing
command").

### Changing the loggers while the node runs

`psinode::logging::reload(&Config) -> Result<(), LogError>` replaces the
whole set at once (documented at the top of `psinode/src/logging.rs`): on an
error nothing has changed; a logger that keeps its name and what it writes
to keeps it open (C++ `update_sink`).

**Differs.** The C++ keeps a file logger's open file when its `filename` or
`target` changes and applies the new names from the next rotation; here a
logger whose files changed is closed (its file rotated) and started on the
new names. The C++ dereferences a null pointer when a file logger that had
no `rotationTime` is given one while running (`log.cpp:1176`); here it just
takes it.

## 2. Records and their attributes

A record is a set of named attributes, each with a type; a filter or a
format reads an attribute only as the type it is registered with
(`psinode-config/src/log/mod.rs`, `ATTRIBUTES`; C++ `do_init`,
`log.cpp:2704`).

| Attribute | Type | Where the C++ sets it | Where `psinode-rs` sets it |
|---|---|---|---|
| `Message` | string | every record | every record |
| `Severity` | `debug` < `info` < `notice` < `warning` < `error` < `critical` | every record | the `log` level; `logging::notice`, `logging::critical` |
| `TimeStamp` | time, UTC | every record (when it is made) | the same |
| `Host` | string | `gethostname` | the same |
| `Process` | string | the executable's name (`psinode`) | the same (`psinode-rs`) |
| `ProcessId` | process id | every record | the same |
| `Channel` | string | the logger object: `chain`, `block`, `consensus`, `p2p`, `http`, `service`, `transaction`; none for `loggers::generic` | the `log` target; none for target `psinode`. Other crates' records (warnings and errors only) have their module path |
| `BlockId` | checksum | `PSIBASE_LOG_CONTEXT_BLOCK` (`ForkDb.hpp`, `blocknet.hpp`) | the same records: the node crates write `block <num> <id>: text`, `logging.rs` takes the prefix off |
| `PeerId` | `int` | the connection's logger (`peer_manager.hpp:70`) | the same records: `[peer <n>] text`, prefix taken off |
| `RequestMethod`, `RequestTarget`, `RequestHost` | string | "Handled HTTP request" | the same record (`psinode/src/http.rs`) |
| `ResponseStatus` | `unsigned` | the same | the same |
| `ResponseBytes` | `uint64` | the same | the same |
| `ResponseTime` | microseconds | the same | the same |
| **`RemoteEndpoint`** | string | every record of an HTTP session; every record of a peer connection (`websocket.cpp:47`); outgoing requests (`send_request.cpp:290`) | "Handled HTTP request" (before); now also every record of a peer (`peer_manager.rs` tells `logging::set_peer_endpoint`). **Open:** the other records of an HTTP session, outgoing requests |
| **`Service`** | account | records a node-local service sends to the log socket (`LogSocket.cpp:23`), channel `service` | the same records. They reach the log as `[<service>] text` on no channel (`psinode-http/src/node.rs`); `logging::emit_record` makes `Service` and `Channel = service` of that |
| **`TransactionId`** | checksum | one record: "Transaction failed: ..." of a transaction no block can hold (`ForkDb.hpp:2137`) | the same record (`fork_db.rs` writes the id after the text; `logging.rs` takes it off) |
| **`BlockHeader`** | block header, without `authCode` | with `BlockId`, by `PSIBASE_LOG_CONTEXT_BLOCK` | `psinode_config::log::scope::block(&header, &id)` sets both for the records logged while it lives. Used for "Read head block" (`run.rs`). **Open:** the records of `psinode-native/src/fork_db.rs`, `psinode/src/blocknet.rs` and `snapshot.rs` have `BlockId` and not `BlockHeader`: those files are consensus paths (`doc/consensus/paths.txt`) and were not touched. The change there is one line a site: `let _block = scope::block(header, id);` |
| **`Trace`** | transaction trace | `<service>::recv/serve/close succeeded/failed` records (`handle_request.cpp:636,670,1419`, `close.cpp`, `websocket.cpp:104`, `send_request.cpp:243`, `ForkDb.hpp:2223`), the callbacks of `BlockContext.cpp`, and with them "Handled HTTP request" | `scope::scoped("Trace", ...)`. Used for `x-http::recv succeeded/failed` of a producer message (`producer.rs`). **Open:** the `serve` / `recv` / `close` records of `psinode-http` (`handle_request.rs`, `websocket.rs`: being rewritten on `claude/http-off-main-2277`) and the callback records of `psinode-native/src/block_context.rs` (a consensus path) |
| `PackTime`, `ServiceLoadTime`, `DatabaseTime`, `WasmExecTime` | microseconds | "Handled HTTP request" of a query (`handle_request.cpp:639-642`) | **Open:** not set. `psinode_http::RequestLog` does not carry them |

The five in bold are the five the Rust node did not attach before this
work (`psinode/NOTES.md`: "`BlockHeader` ..., `Service`, `TransactionId`,
`Trace`, `RemoteEndpoint`"). `Trace` and `BlockHeader` are attached through
thread scopes, which any crate that depends on `psinode-config` can use;
`psinode-native` does not depend on it today.

`TraceConsole` (a format only) is the console output of `Trace`.

Things a filter or a JSON reader might not expect, all C++ behaviour and
kept: a logger's filter never sees `Message`; the `{Json}` format has no
`Channel`, no `Service`, never prints `PeerId` (it reads it as
`unsigned`; it is an `int`), and puts a newline after the `Bytes` and `Time`
members of `Response` (`std::endl`, `log.cpp:338`, `:342`), so a file of
`{Json}` records is not one record a line.

## 3. Filters

```text
filter  := term (("and" | "&" | "or" | "|") term)*
term    := ("not" | "!") term | "(" filter ")" | test
test    := Attribute                       the record has the attribute
         | Attribute op value              = != < > <= >=
value   := "quoted \" text" | text up to white space or one of & | : { } ( ) "
```

`and` binds tighter than `or`. A comparison is false when the record does
not have the attribute, whatever the operator. Strings compare as bytes;
severities in the order above; times are `YYYY-MM-DDThh:mm:ssZ`; checksums
64 hex digits; accounts take `=` and `!=` only; `BlockHeader` and `Trace`
can only be tested for presence. The parser is the C++ one state for state
(`psinode-config/src/log/filter.rs`, with the texts of its refusals);
`psinode-config/NOTES.md` lists what it accepts that the documentation does
not say.

## 4. Formats

`{Attribute}`, `{Attribute:spec}`, `{?filter:format}` (if the filter
matches; here `Message` is visible), `{?:format}` (if the record has every
attribute the format names), `{{` and `}}`. Compound formats: `{Json}`,
`{Syslog:<facility>;<bsd|rfc3164|rfc5424|glibc>}`, `{Escape:chars:format}`,
`{Indent:width:format}`, `{FrameDec:format}`, `{TraceConsole}`.
`{Severity:d}` is the syslog number. Output is the C++ output byte for
byte, checked against a C++ node's records (`psinode-config/tests/
cpp_log_lines.rs`, 16,346 lines in 14 formats).

## 5. File logger: names, rotation, collection

### File name patterns

`filename` and `target` may hold placeholders, in the file name only (not
the directory):

| | |
|---|---|
| `%N`, `%5N` | the file counter, zero filled to the width. One per pattern |
| `%Y` `%y` `%m` `%d` `%H` `%M` `%S` | year (4, 2 digits), month, day, hour, minute, second of the moment the name is made |
| `%f` | microseconds, six digits |
| `%%` | `%` |

The counter starts at 0 and goes up by one for each file opened; `filename`
and `target` use the same counter (a file is rotated to the target name
with the counter it was opened with). When the logger starts it reads the
names in the target's directory (or, with no target, beside `filename`)
and the counter goes on from the highest one a matching name has, whoever
made the file: so that the next name is not one that is taken. Which files
are the logger's own, to count toward `maxFiles` and `maxSize` and to
delete, is a different question, answered by its manifest ("Collection").

**Differs.**
* The date in a name is **UTC**. Boost's is local time, although
  `rotationTime` and every timestamp in the log are UTC, so that a file
  rotated at `00:00:00Z` is named for whatever day it is locally.
* Any other placeholder is **refused when the logger starts**. Boost
  formats the name with its date-time facet (which takes `%b`, `%j`, `%F`
  and more) and then cannot find such files again: its scan throws
  "Unsupported placeholder used in pattern for file scanning", but only
  once a file is there to be matched.
* A file logger with no `filename` is refused. Boost's default is
  `%5N.log` in the process's working directory.

### When a file is rotated

Rotation is decided when a record is about to be written, never between
records (there is no timer; C++ the same).

* **By size**: the file has something in it and `size + len(record) >
  rotationSize` (the newline is not counted, as in Boost).
  **Differs:** Boost also rotates an empty file for a record longer than
  `rotationSize`, leaving an empty rotated file; here the record is written
  to the empty file.
* **By time**, `rotationTime`:

  | Written | Means |
  |---|---|
  | `hh:mm:ssZ`, `Thh:mm:ssZ` | every day at that time |
  | `DDThh:mm:ssZ` | every month on that day |
  | `MM-DDThh:mm:ssZ` | every year on that date |
  | `PnYnMnDTnHnMnS`, `PnW` | so long after the first record checked against it, then so long after each rotation |
  | `R/YYYY-MM-DDThh:mm:ssZ/<duration>` | every such duration counted from that start |

  All UTC. The first record written to an open file after the logger
  starts only fixes the next time; a record at or after that time rotates
  the file first. So a file is rotated by the first record after the time
  (and named for that moment), a node that was down at the time rotates at
  the next one, and a duration counts from the first record after a start,
  not from when the file was made. All as in the C++.

  **Differs.**
  * A day the month does not have (`31T...` in April, a month added to
    January 31) is the last day of the month. The C++ means that
    (`log.cpp:802`, `:875`) and returns the unclamped date at `:806`.
  * Months of a repeating interval are calendar months. The C++ adds
    `std::chrono::months` to a time point (`log.cpp:972`), which are
    30.436875 days each: `R/2020-01-01T00:00:00Z/P1M` drifts off the 1st.
  * A time of day is strictly after now. The C++ answers `now` for a
    record written at the very time and rotates twice (`log.cpp:808`).
  * A duration of nothing (`P0D`, `PT0S`) is refused, "Invalid duration".
    The C++ rotates on every record (`P0D`) or divides by zero in
    `repeating_interval` (`log.cpp:970`).
* **At the end**: when the logger is stopped or replaced, a file with
  anything in it is rotated (Boost's final rotation, on by default; C++
  the same). So every clean stop makes a rotated file. A node that is
  killed leaves its file, and the next start appends to it.

### What rotating does

The file is closed. With a `target`, it is renamed to the target name made
from its counter and the time now (copied and deleted where a rename
cannot be); then the collector takes it. Then the next file is opened:
`filename` with the next counter. On the first open after a start, if
`filename` has a counter and the newest counted file is in the directory
where rotated files are kept, that file is appended to instead of a new
one being started (and rotated at once if it is already full).

With no `target` and a `filename` without a pattern there is nothing to
rotate to: the same file is opened again and goes on growing (C++ the
same). Give a `target`, or a counter or a date in `filename`.

**Differs.** With no `target`, rotated files are kept where `filename` is.
The C++ takes the directory of the (empty) target there (`log.cpp:1076`)
and so moves every rotated file into the database directory.

### Collection (`maxFiles`, `maxSize`)

The collector knows the rotated files, oldest first (by modification time).
When it takes a file it first deletes the oldest ones while `total size +
new file > maxSize` or `count >= maxFiles`; a file it cannot delete is
skipped. The file being written is not counted. `maxFiles = 0` keeps the
one just rotated. A file rotated into a directory where its name is taken
gets a five digit number after its name.

**What may be deleted: only what this logger rotated itself.** The names
of the files it has rotated are kept in a manifest beside them,
`.<target pattern>.rotated` (with no target, `.<filename pattern>.rotated`),
one name a line, rewritten (a new file renamed into place) at every
rotation, read at every start. A file is deleted only if all of these
hold at that moment:

* its name is in the manifest, written there by a rotation of this logger
  (this run or an earlier one);
* the name has no directory part and is one the pattern can make (the
  date and counter fields are parsed, not globbed);
* it is a regular file, by `lstat`: a symbolic link is neither followed
  nor removed;
* it is in the collector's own directory.

Anything else in the manifest is forgotten and left alone. A file that is
in the directory and merely has a name the pattern could have made (put
there by hand, by another program, by another logger) is never counted
and never deleted. A manifest that is lost or cannot be written costs
only the collection of those files: they stay until someone removes them.
A rotated file is not renamed over a file the logger did not rotate
either: the name gets a number after it.

Why a manifest and not the names: a name can only say that a file LOOKS
like one of the logger's. `node-%N.log` in a directory an administrator
points anywhere matches files the node never wrote, and no check of the
name can tell them apart; the record of what was rotated can.

**Differs.** Boost deletes by scan: when the logger starts, every regular
file in the target directory whose name matches the pattern becomes the
collector's (`scan_for_files`, `text_file_backend.cpp:991-1054`, called
from `log.cpp:1149` with `scan_matching`), and the oldest of them are
removed at the next rotation (`store_file`, `:922-950`). Also: each logger
here has its own collector. Boost has one for each target directory,
shared by every file logger that keeps files there, with the smallest of
their limits (and limits that are only ever tightened while one of them
lives).

### A full disk, and every other failure to write

Logging never stops the node and never raises an error into the code that
logged. A record that cannot be written (the write fails, the next file
cannot be opened, the syslog socket has no reader, the pipe's command has
exited) is lost and counted for that logger; the file stays open and the
next record is tried. A rename or a delete that fails is passed over. The
first record that can be written again is preceded by one line in the
logger's own format, severity `warning`, channel `log`:

```
3 log records lost: No space left on device (os error 28)
```

`Logger::stats()` has written and lost for each logger. A failed open does
not use up a counter value.

**The C++**: Boost notices the failed stream on the next record, closes the
file, hands it to the collector if it is not empty (without renaming it to
the target) and opens the next file; a file that cannot be opened is a
`filesystem_error` thrown out of the logging statement (no exception
handler is set on the core or the sinks), into whatever code was logging.
A record that was not written is not counted and not reported.

**Open.** A `pipe` logger whose command does not read blocks the thread
that logs once the pipe is full (64 KiB). C++ the same.

## 6. The admin log stream

### Protocol (C++, `/native/admin/log`; x-admin's log page)

* `GET /native/admin/log` with a WebSocket upgrade, on the admin host,
  same-origin only (`forbidCrossOrigin`), let through by the admin service
  like every `/native/admin` target.
* The node sends nothing until the reader has sent a configuration: a text
  message, a JSON object `{"filter": <text>, "format": <text>}`, both
  optional, other members skipped. No filter: every record. No format:
  `{Json}`.
* Each record is one text message, formatted by the reader's format. The
  reader may send a new configuration at any time; it holds from the next
  record on.
* A configuration that does not parse closes the socket with code 1008
  (policy error) and the reason as text (x-admin shows it under the filter
  box).
* `{Json}` is one object: `Message`, `Host`, `Process`, `ProcessId`,
  `TimeStamp` (`YYYY-MM-DDThh:mm:ss.mmmZ`), `Severity`, then if present
  `RemoteEndpoint`, `BlockId`, `BlockHeader`, `TransactionId`, `Request`
  (`Method`, `Target`, `Host`), `Response` (`Status`, `Bytes`, `Time`),
  `PackTime`, `ServiceLoadTime`, `DatabaseTime`, `WasmExecTime`. x-admin
  needs `TimeStamp`, `Severity`, `Message` and shows `RemoteEndpoint`,
  `BlockId`, `Request`, `Response`.

### What is built: the source side

`psinode-config/src/log/stream.rs` and the reader functions of
`core::Logger`, re-exported by `psinode/src/logging.rs`:

| The socket side calls | When |
|---|---|
| `logging::stream_open(socket_id, wake)` | the upgrade is accepted |
| `logging::stream_configure(socket_id, text) -> Result<(), LogError>` | a text message arrives. `Err(e)`: close with 1008 and `e.0` |
| `logging::stream_deliver_to(socket_id, &mut \|frame\| -> Sent)` | after `wake`, and when a socket that answered `Sent::Later` can take more. One text message per frame |
| `logging::stream_close(socket_id)` | the socket closes |

Each reader has a queue of at most 1,024 records and 1 MiB
(`CAPACITY_FRAMES`, `CAPACITY_BYTES`). A thread that logs filters the
record for the reader, formats it, and pushes the text: one short lock of
that reader's queue, never a wait. `wake` is called from that thread when
the queue was empty: it must return at once and must not log. A queue that
is full takes no more; where records were refused the reader gets one
record in their place, in its own format, severity `warning`, channel
`log`:

```
50 log records dropped: this reader is slow
```

A reader counts in what is wanted (section 7) from its first configuration
until it closes: an admin page that asks for `debug` makes the node format
debug records for it, and stops costing anything when it goes.

**Differs.** The C++ queue (`LogQueue.hpp`) has no bound: a reader that is
connected and does not read grows the node's memory by every record its
filter passes, for as long as it stays. `LogQueue::push` takes a mutex on
the thread that logs and `cancel` reads the callback without it.

**Attached.** `psinode-http` accepts the upgrade of `/native/admin/log`
(`handle_request.rs`; cross-origin requests are refused as for the other
admin targets) and the connection serves the reader itself, on its own
thread (`server.rs`, `websocket::LogStream`): the four calls above, with
`stream_deliver_to(socket_id, ...)` for the one reader. `wake` posts to the
connection. It takes records only while fewer than 64 messages wait to be
written to the socket, so a reader that does not read holds those and the
bounded queue above, and no thread of the node waits for it. Binary
messages from a reader are ignored. A close reason is cut to 120 bytes
(a close frame holds 123). `psinode/live/logging_live.py` reads the stream
on a running node.

## 7. What a record costs

The rule is gofractally/psibase#2401: each log consumes resources and has
to be justified.

* **A record nobody wants** (no logger's and no reader's filter could pass
  its channel and severity): one comparison in the `log` macro against the
  least severity anything wants, or that and one atomic load
  (`Logger::wants`). Its text is not formatted, nothing is allocated, no
  lock is taken. `psinode/tests/logging_cost.rs` counts allocations and
  formats over 100,000 such records: 0 and 0.
  The table behind `wants` is by channel and severity and is exact for
  filters on those two. A filter on anything else (`PeerId = 3`,
  `ResponseStatus >= 500`) lets its channel and severity through, and the
  record is made (its text formatted once) before the filter refuses it.
* **A record somebody wants**: made once; each logger and reader filters
  it and only one that passes it formats it. The set of loggers is read
  without a lock (each thread keeps the current set and compares a
  generation number). Writing takes the lock of the one logger written to.
* **Counters** (written, lost, dropped) are kept under the lock of the
  logger or queue they belong to, which the writer holds anyway. There is
  no shared counter on the path of a record nobody wants.

**Open.** `psinode/src/http.rs` makes the whole "Handled HTTP request"
record before asking whether anyone wants it (`request_record`, then
`emit`): a dozen allocations for each request at the stock filter. One
line fixes it (`if logging::wants("http", level)`); the file is being
rewritten on `claude/http-off-main-2277` and was not touched. Likewise
`psinode-native/src/fork_db.rs` formats `block <num> <id>` for a block's
debug records whether or not debug is wanted (`block_text`).

**The C++**: every logging statement, wanted or not, takes Boost's core
lock shared, collects the attribute set and runs every sink's filter; only
then is the text made. There is no check of the severity before that.
