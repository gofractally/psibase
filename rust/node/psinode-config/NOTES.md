# psinode-config: notes

Part of task T22 of `doc/rust-node-port-plan.md` (logging, configuration and
command line): the config file and the loggers. The command line and the
host configuration are in `rust/node/psinode` (its `NOTES.md` has the results of
the configuration checks, which exercise this crate's config file code).
"Verified" means "compared with what the reference `psinode` 0.29.0 did"
(`/Users/dlarimer/psibase-cpp-reference`, run in place, never written to).

## What exists

| Where | C++ | What |
|---|---|---|
| `src/config_file.rs` | `ConfigFile.{hpp,cpp}` | `parse_config_file` (the file as options), `ConfigFile` (the editor: `parse`, `set`, `set_multi`, `keep`, `write`) |
| `src/log/mod.rs` | `log.hpp`, parts of `log.cpp` | `Level`, `TimeStamp`, `Value` (an attribute with its C++ type), `Record`, the attribute table, `sanitize` |
| `src/log/filter.rs` | `filter_parser`, `make_simple_filter_factory` (`log.cpp:1607-1943`, `:2240-2357`) | the filter language |
| `src/log/format.rs` | `formatter_parser`, the formatters (`log.cpp:194-655`, `:1946-2190`, `:2366-2702`) | the format language: attributes, conditions, `Json`, `Syslog`, `Escape`, `Indent`, `FrameDec`, `TraceConsole` |
| `src/log/config.rs` | the sink configurations, `log_config::init`, `Config::fromJson` / `toJson`, `to_config` (`log.cpp:660-1570`, `:2772-3062`) | `Config`: from the `logger.*` options, from and to JSON, to the config file; `LogReaderConfig` |
| `src/log/core.rs` | Boost.Log's core and sinks | a small core: console, file (append only), local socket, pipe |
| `src/prefix.rs` | `prefix.{hpp,cpp}` | `install_prefix` |
| `capture/log_capture.py` | — | captures a C++ node's records in every format, with what each record was |
| `fixtures/log/` | — | a sample of one capture |
| `tests/cpp_log_lines.rs` | — | formats and filters against the capture |

**Placement.** The plan (5.1) puts `config_file` and `log` in
`psinode-native`. That crate does not exist on this branch and will depend
on the VM. The command line needs both now, and every node crate will log;
so they are in a crate of their own with no dependency beyond `psibase`
(attribute types and their JSON), `psio` and `libc`. Moving the modules
later is a rename.

## The config file (`ConfigFile.cpp`)

The INI dialect of `boost::program_options` with additions. Rules, each as
the C++ has it:

* A line is a section header if, without its `#` comment, it starts with
  `[` and ends with `]`. A trailing `.` of the name is dropped. Keys after
  it are `section.key`.
* Otherwise a line with a `=` is `key = value`; key and value are trimmed.
  If the first character that is not white space is `#` the key is
  *disabled*: not an option, but the place where the editor will put the
  key back. A line without `=` is nothing.
* A value is **expanded** unless the options say no for its key (psinode:
  keys ending in `.command`): an unquoted `#` starts a comment; `"` is
  dropped (so quotes protect `#` and nothing else); `\n` is a newline and
  `\x` is `x`; `$NAME` is the environment variable (nothing if unset; a `$`
  not followed by a name stays).
* An option whose name is not registered is an error
  (`<file>:<line>: Unknown option <key>`) unless unregistered options are
  allowed (psinode allows them and gives them to the services).
* Lines are bytes. A value that is not UTF-8 is reported
  (`ConfigOption::valid_utf8`); psinode refuses to publish it.

The editor keeps comments and order. `set` replaces the first enabled (or
else disabled) line of a key, keeping the original spelling if the value is
the same; a new key goes after the last line the editor touched in its
section, with a comment line before it if one is given; a new section goes
at the end. `keep` keeps a key's lines. On `write`, every key of the old
file that was neither set nor kept is commented out (`# key = old`), and a
section left with no key is removed with its comments. `write(true)` leaves
them (used when only a key is added). Values are written escaped (`\` before
`\ " $ #`, `\n` for a newline) so that they read back.

**Verified**: every config file the C++ node rewrote in the configuration
check is byte-identical with what this code writes for the same change; see
`rust/node/psinode/NOTES.md` for the counts. The unit tests of
`config_file.rs` are written from the C++ and agree with those runs.

Accidents of the C++ that are kept because the output has to be the same
(each has a test):

* A file with no line that is neither a comment nor blank (an empty file)
  has no place for top level keys; the editor makes a section with an empty
  name for them: `\n[]\nkey = value\n`. It reads back as the top level.
* `ConfigFile::edit` asks `expandValue` about the key *without its section*,
  while new lines ask about the full key. psinode's rule is about the full
  key (`.command`), so an existing `command` of a pipe logger that changes
  is written escaped, although it is read without unescaping
  (`ConfigFile.cpp:434`).
* `parseLine` looks for a trailing comment in the value and does not use
  what it finds (`ConfigFile.cpp:239-258`); harmless, `expand` removes it.

## Logging

### Records and attributes (`log.cpp:2705-2771`, `do_init`)

A record is a set of named attributes. The filter and format languages know
24, each with the C++ type it is read as:

| Attribute | Type | Set by |
|---|---|---|
| `Message` | string | every record |
| `Severity` | `debug` < `info` < `notice` < `warning` < `error` < `critical` | every record |
| `TimeStamp` | time | every record (global) |
| `Host`, `Process` | string | every record (global: `gethostname`, the executable's name) |
| `ProcessId` | process id | every record (global) |
| `Channel` | string | loggers of `p2p`, `consensus`, `chain`, `block`, `http`, `service`, `transaction` |
| `Service` | account | records of services (`LogSocket.cpp`) |
| `RemoteEndpoint` | string | HTTP sessions, peers |
| `PeerId` | `int` | peer connections |
| `BlockId`, `TransactionId` | checksum | block and transaction scopes |
| `BlockHeader` | block header | block scopes |
| `Trace` | transaction trace | transactions, HTTP requests |
| `RequestMethod`, `RequestTarget`, `RequestHost` | string | HTTP requests |
| `ResponseStatus` | `unsigned` | HTTP responses |
| `ResponseBytes` | `uint64` | HTTP responses |
| `ResponseTime`, `PackTime`, `ServiceLoadTime`, `DatabaseTime`, `WasmExecTime` | microseconds | HTTP requests |

**The type matters**: the C++ reads an attribute with
`boost::log::extract<T>`, which finds nothing when the value has another
type. `Value` therefore has one variant per C++ type and a format or filter
only reads the variant its attribute is registered with. The existing case:
connections attach `PeerId` as `int`; `{PeerId}` reads `int` and prints it;
the JSON format reads `unsigned` and never prints it.

### Filters (`filter.rs`; grammar in its module comment)

Ported state for state from `filter_parser`. Things a reader of
`doc/src/run-infrastructure/administration/logging.md` might not expect, all
verified against the C++ (the config corpus has an entry for each):

* A comparison is false when the record lacks the attribute, for every
  operator: `RemoteEndpoint != x` is false for a record without one.
* An unquoted value ends at white space or any of `& | : { } ( ) "`. A
  time has colons, so `TimeStamp > 2020-01-01T00:00:00Z` is "invalid
  timestamp value"; it has to be quoted.
* In the **config file** the file's own quote handling comes first: `"` is
  dropped. So `filter = Message = "two words"` reaches the filter parser as
  `Message = two words` and is "Invalid filter"; write `\"two words\"`.
* `and`, `or`, `not` need white space or `(` after them; `&`, `|`, `!` do
  not. `&&` is not an operator ("Unknown attribute ").
* `TraceConsole` in a filter means "has a `Trace`".
* Numbers are read by `boost::lexical_cast`: `ResponseStatus < -1` is
  accepted and means "below 4294967295".
* An empty filter is "Unknown attribute " (a logger with no `filter` line
  passes everything; one with `filter =` is refused).

### Formats (`format.rs`)

Ported from `formatter_parser`. Every format's output was compared with the
C++ node's (below). Details that are kept:

* `{Indent:N:...}` puts a line break before its text when something
  precedes it in the record that does not end with a line break. (Until
  gofractally/psibase#2651 both nodes wrote the break after a line break
  too, an empty line: the C++ condition ended `&& !os.str().back() != '\n'`,
  which is always true. Both were corrected together.)
* `{Json}` (`log.cpp:194-331`): members in a fixed order; `Bytes` and `Time`
  of `Response` are followed by a line break (`std::endl`), inside the
  object; `PeerId` never appears (above); a record without a `Message`
  would start with a comma. Strings are I-JSON; a message that is not UTF-8
  has every byte above ASCII replaced by U+FFFD.
* `{Syslog:...}`: a second facility replaces the first (the C++ means to
  refuse it but never records that it saw one). `bsd` / `rfc3164` and
  `glibc` print the **local** time (`localtime_r`), `rfc5424` UTC with
  milliseconds.
* `{Message}` replaces control characters other than tab, and DEL, with
  spaces. `{TraceConsole}` is raw.
* A sink writes a line break after a record unless its text ends with one
  (Boost's `auto_newline_mode::insert_if_missing`); the default format ends
  with `{Indent:4:{TraceConsole}}`, so a record with console output has no
  extra blank line.

Not ported: the GELF formatter (`gelf_formatter`, `log.cpp:149-192`) is
defined in the C++ and not reachable from any format.

### Logger configuration (`config.rs`)

Types: `console` (standard error), `file`, `local` (unix datagram socket),
`pipe` (a shell command). **A type that is none of these is a console
logger**, and so is a logger with no type: the C++ never refuses a type.
A console logger's other options are not looked at.

`file` options: `filename`, `target` (made absolute against the database
directory; the directory part canonical), `rotationSize`, `maxSize` (in the
config file with units `B KiB MiB GiB TiB PiB EiB KB MB GB TB PB EB`; in
JSON a number, or a decimal string above 2^53 − 1), `maxFiles`,
`rotationTime` (`[[MM-]DDT]hh:mm:ssZ`, an ISO 8601 duration `PnYnMnDTnHnMnS`
/ `PnW`, or `R/<time>/<duration>`), `flush` (config file: `true yes on 1`
or empty / `false no off 0`; JSON: a boolean).

From the config file (`Config::from_options`, C++ `log_config::init`): the
options arrive in order of their full name, and the logger of an option is
everything up to the last dot. A logger whose options are interrupted by
another logger's (names `a` and `a.g`) loses the ones that come after; kept.

JSON (`to_json`): `type`, `filter` (if not empty), `format`, then the
options of the type. **A pipe logger's `command` is not in the JSON** in the
C++, so a configuration read back through the admin API has a pipe logger
without a command, which is refused ("Missing command"): a node with a pipe
logger cannot be reconfigured through x-admin without re-entering the
command. Kept, and worth fixing in both.

## The logging core (`core.rs`, `rotation.rs`, `stream.rs`)

Written out as a contract in `rust/node/psinode/LOGGING.md` (gap 6 of the
Rust node's parity list, gofractally/psibase#2389): the logger types and
keys, every attribute and where it comes from, the file logger's rotation
and collection rules against Boost's, the admin log stream's protocol and
its source side, what a record costs, and each place where this differs
from the C++ on purpose.

| | C++ (Boost.Log) | Here |
|---|---|---|
| console | `std::clog`, flushed | the same |
| file | name patterns, rotation by size and time, a collector that enforces `maxFiles` / `maxSize`, scanning for old files | the same (`rotation.rs`), with the differences LOGGING.md section 5 lists |
| local | one datagram per record | the same |
| pipe | `/bin/sh -c`, working directory the database directory | the same |
| reconfiguration while running (`update_sink`) | yes | `Logger::reload`: the set is replaced at once; a logger that writes to the same thing keeps it open |
| the HTTP log stream (`LogReader`, `LogQueue`) | yes, unbounded | the source side: a bounded queue for each reader, with a marker for what was dropped (`stream.rs`). Not attached to a WebSocket |
| loggers with attributes (channel loggers, scoped attributes, `PSIBASE_LOG_CONTEXT_BLOCK`) | Boost sources | `scope.rs`: attributes of what the thread is doing; `Record::new(...).with(...)` |
| a record nobody wants | the core's shared lock, the attribute set, every sink's filter | one atomic load (`Logger::wants`) |

## How to run

All commands from `rust/node`.

```sh
# The tests, with the stored capture:
perl -e 'alarm 900; exec @ARGV' cargo test -p psinode-config
cargo clippy --no-deps -p psinode-config --all-targets

# A new capture (about a minute) and its sample:
perl -e 'alarm 590; exec @ARGV' python3 psinode-config/capture/log_capture.py \
    --build /Users/dlarimer/psibase-cpp-reference --out /tmp/psinode-rs-prover-logs \
    --reduce psinode-config/fixtures/log

# The tests over the full capture as well:
PSINODE_LOG_CAPTURE=/tmp/psinode-rs-prover-logs \
  perl -e 'alarm 900; exec @ARGV' cargo test -p psinode-config --test cpp_log_lines -- --nocapture
```

The capture needs Python 3 with `requests` and the build tree. It makes a
new `/tmp/psinode-rs-prover-*` directory, its nodes listen only on unix
sockets inside it, every child is killed by PID, and it fails if a process
naming the directory is left.

## How the formats were compared

A C++ node is given one file logger per format under test, with the format

    {FrameDec:<PROBE>}{FrameDec:<format under test>}

`PROBE` writes every attribute as a presence mark (`{?X:1}{?not X:0}`) and
a length-prefixed value (`{FrameDec:{X}}`), then the console output and
`{Json}`. So each record in each file carries what the record was. The test
rebuilds a `Record` from the probe (the header and the trace by reading
their JSON into `psibase::BlockHeader` and `psibase::TransactionTrace` with
PSIO, which also shows that Rust reads and writes the same JSON for them),
formats it, and compares the bytes. Filters: one logger per filter writing
only the probe; the records of the unfiltered logger that the Rust filter
passes must be the records in the filter's file (as multisets: two threads
can reach two loggers in different orders).

The node booted a chain, got a producer key and a peer, served requests
that succeeded and failed, and applied and refused transactions.

## Results (capture of 2026-12-02, `fixtures/log/meta.json`)

The capture has 1,168 records. Every one of the 24 attributes occurs
(`Service` once: x-admin's notice that the node has no chain); severities
`debug`, `info`, `notice`, `warning`; channels `chain`, `block`,
`consensus`, `p2p`, `http`, `transaction`, `service` and none; 79 records
with console output of a service; the largest record's probe is 110 KB.

| | Stored sample (257 records, 1.0 MB) | Full capture (1,168 records, 153 MB) |
|---|---|---|
| Lines identical, 14 formats (the probe, which prints every attribute on its own, and the format under test) | 3,598 of 3,598 | 16,346 of 16,346 |
| Filters whose passed records are the same, of 18 | 18 | 18 |

The formats: the stock format of `config.in`; the two of the
documentation; `{Json}`; `{Syslog:rfc5424}`, `{Syslog:local1;rfc5424}`,
`{Syslog}` (BSD, local time), `{Syslog:glibc;user}` with `{Severity:d}`;
the documentation's alert command with `{Escape}`; a format of nested
conditions, `{?filter:}`, `{Indent}` of console output and `{{`; `{BlockHeader}`
and `{Trace}` as JSON; the HTTP attributes and timings; `{Indent}` after
text and with nothing; conditions on `Message`. The filters: comparisons on
severity, channel, numbers, times, strings; presence and absence; `and`,
`or`, `not`, parentheses, `&` and `|`; `TraceConsole`; `Service = x-admin`;
`Message > "P"` and `not Message`.

Two things the capture showed that reading the C++ had not:

* **A logger's filter does not see `Message`.** Boost.Log filters on the
  attributes and composes the message of a record that passed. `Message >
  "P"` as a logger's filter passes nothing; `not Message` passes everything.
  Inside a format (`{?Message > "P":...}`) the message is there. `Filter::
  passes` (a logger's filter) and `Filter::matches` (inside a format) are
  the two meanings.
* **A node that is shutting down may give a record to some loggers and not
  to others**: one "Connection closed" record of the 1,168 is in 8 of the
  14 format files. The filter comparison is over the records every file
  has.

## Not verified

* **x86-64 and Linux.** Everything ran on arm64 macOS.
* **Severities `error` and `critical`**, and a record with a `Service`
  other than the one x-admin notice: none occurred in the capture.
* **A format outside `{FrameDec:...}`**: the C++ files have every format
  inside one (that is how a record is delimited), where `}}` is not an
  escape. The top-level escape `}}` is from reading the parser.
* **`{Syslog}` in a time zone other than the capture's** (America/Denver),
  and across a change of daylight saving time.
* **Messages that are not UTF-8** against the C++ (the rule is from reading
  `logJson`).
* **The file sink's rotation and collection**, the local socket sink and
  the pipe sink against the C++: not ported or not compared (above).
* **The `logJson` fallback to `null`**, and JSON of 64-bit numbers above
  2^53 in a header or trace.

## Found in the C++ (nothing changed)

Kept as they are, with tests, because the output or the accepted input has
to match; each is a candidate for a fix in both implementations:

1. `{Indent}` always starts on a new line when something precedes it
   (`!os.str().back() != '\n'`, `log.cpp:2653`).
2. The JSON format never prints `PeerId` (reads `unsigned`, the attribute is
   `int`), and writes `std::endl` inside the object after `Bytes` and `Time`.
3. `{Syslog:a;b}` with two facilities takes the last; the check that should
   refuse it never fires (`has_facility` is never set, `log.cpp:596-628`).
4. A pipe logger's `command` is not part of the JSON configuration, so the
   admin API cannot round-trip a configuration that has one.
5. `ConfigFile::edit` decides whether to escape by the key without its
   section, so a changed `command` is escaped in the file and then read
   unescaped.
6. `FileSinkConfig` takes the directory of `target` where it means the
   directory of `filename` (`log.cpp:1075`), so a file logger without a
   `target` collects its files in the database directory. Seen in the
   capture: after one of the two nodes shut down, the files it had been
   writing as `logs/<name>.log` were in its database directory (the other
   node's stayed in `logs/`; why the two differ was not looked into).
7. Quotes in a `filter` or `format` of the config file are eaten by the
   file's own quote rule; the documentation's filter grammar ("double-quoted
   string") does not say that they have to be escaped there.
8. `Message` cannot be used in a logger's filter (above); the
   documentation lists it as a formatter-only attribute, and the filter
   parser accepts it silently.
9. A record logged during shutdown reaches only some of the loggers.
