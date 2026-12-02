# psinode (Rust): notes

Part of task T22 of `doc/rust-node-port-plan.md`: the command line, the
config file as options, the host configuration and its JSON, and the
rewriting of the config file. (The config file reader and editor and the
loggers are `rust/psinode-config`; this crate uses them and its checks
exercise them.) The binary is `psinode-rs`.

**`psinode-rs` does not start a node.** It reads its command line and its
config file as the C++ `psinode` does and prints the configuration a node
would run with. `src/run.rs` is where the run loop goes.

"Verified" means "compared with what the reference `psinode` 0.29.0 did"
(`/Users/dlarimer/psibase-tokens2-build`, run in place, never written to).

## What exists

| Where | C++ | What |
|---|---|---|
| `src/program_options.rs` | `boost::program_options` (`cmdline.cpp`, `options_description.cpp`, `value_semantic.cpp`, `variables_map.cpp`) | the command line reader, the variables map, the help formatter, the error texts |
| `src/options.rs` | `programs/psinode/main.cpp:54-300`, `:2401-2700` | the options of psinode with their defaults and checks; `byte_size`, `Timeout`, `MountArg`; `parse` (C++ `parse_args` and the code around it) |
| `src/listen.rs` | `libraries/psibase_http/http.cpp:260-423` | `ListenSpec`: `--listen` values, their config file text, their JSON |
| `src/ip.rs` | `common/src/SocketInfo.cpp:123-460` | `usage-trusted-proxy` prefixes |
| `src/config.rs` | `main.cpp:1308-1540`, `:2013-2028`, `:2222-2240` | `PsinodeConfig`, the configuration document, `to_config`, rewriting the config file for a new host configuration and for new keys |
| `src/run.rs` | `main.cpp:1588` (`run`) | `prepare` (engine, loggers, the document) and, for now, printing it |
| `src/main.rs` | `main.cpp:2401` (`main`) | `psinode-rs` |
| `src/bin/config_tool.rs` | — | `psinode-config-tool`, for the check |
| `capture/config_check.py`, `capture/config_corpus.py` | — | the differential check and its corpus |
| `fixtures/` | — | what one run of the check recorded |
| `tests/` | — | the corpus replayed without a node |

## The interface, as the C++ has it

### Command line

`psinode <database> [options]`. The first argument is the database if it
does not start with `-`; without one, "database is required". The options
are those of `psinode --help`; the help text of `psinode-rs` is the same
8,587 bytes.

How a command line is read is Boost's default style and is ported, not
approximated (`program_options.rs`):

* `--name value`, `--name=value` (an empty value after `=` is an error),
  `-n value`, `-nvalue`, switches grouped (`-hV`).
* **A long option may be shortened to any prefix that only one option
  has**: `--prod` is `--producer`; `--pro` is an error naming `--producer`
  and `--proof-timeout-ms`.
* A value that follows an option is taken even if it starts with `-`,
  unless it is exactly a short option the program has (`-p -l` is "the
  required argument for option '--producer' is missing"; `-p --listen`
  makes the producer `--listen`).
* **Options the program does not know are kept**, with the positional
  arguments, in order, as the command line of the services (`service.argv`
  of the configuration document): `--host psibase.localhost --p2p`. An
  unknown option does not take the next argument as its value; that
  argument is positional. (x-admin then reads them. It refuses what it does
  not know and the node does not come up: "Unknown option: ...". That is
  the service's rule, not the node's.)
* A prefix of a known option is tried before "unknown": `--p` is ambiguous,
  not a service option.
* Values are checked when they are stored, the command line first and then
  the config file; the program's own checks (ranges, known values, files
  that must be readable) run afterwards **in order of the option's name**.
  So of two bad options the one whose name sorts first is reported, and a
  bad value in the config file is not an error if the command line gives
  the option.
* The command line wins over the config file, except for the options that
  add up: `mount`, `pkcs11-module`, `usage-trusted-proxy` (command line
  first, then the file). `listen`, `key` and `tls-trustfile` do **not** add
  up: any on the command line hide all of the file's.
* `--help` and `--version` print to standard error and exit with status 1.
  They win over any error that comes after they were read.

Numbers are read by `boost::lexical_cast`: a leading `+` is accepted, and
for unsigned options so is `-`, which wraps (`--max-websockets -1` is
4294967295; `--service-threads -1` is 2^64 − 1, with which the C++ node
dies making threads). Kept: it is what is accepted.

### Options

The table is `options.rs`, `common_options()`; names, value names, defaults
and descriptions are the C++ ones (the help text is the test). What each
means is in the help. Three are not in the config file (`--help`,
`--version`, and the two of this node only, `--vm-engine`,
`--debug-services`); `logger.*` is only in the config file;
`database-cache-size` is read to say that it was removed.

| Value type | Form |
|---|---|
| size (`database-max-size`, `database-min-free-space`) | digits and an optional unit: `B`, `KiB` `MiB` `GiB` `TiB` or `K` `M` `G` `T` (powers of 1024), `KB` `MB` `GB` `TB` (powers of 1000) |
| `http-timeout` | digits with an optional fraction and unit `s` `ms` `us` `µs` `ns` (seconds without one); `inf`, `off`, `no`, `false` or nothing: none. Written back as `N s`, `N ms` or `N us` |
| boolean (`ui-events`, `transaction-traces`, `usage-metering`) | `on yes 1 true` / `off no 0 false`, any case; empty is on |
| `listen` | `port`; `address[:port]`; `[v6][:port]`; `http://...[/]`; `https://...[/]`; anything with a `/` is a unix socket path |
| `mount` | `hostpath[:mountpath]` |
| `key` | a `ClaimKey` JSON object or a WIF string (`rust/psinode-prover`) |
| `usage-trusted-proxy` | an address or `address/length` |
| `producer` | any text; a text that is not an account name is no producer |

### Environment

| Variable | Read by | Meaning |
|---|---|---|
| `PSIBASE_PASSPHRASE` | `options.rs` (the `passphrase-file` check) | the passphrase of the secrets file when `--passphrase-file` is not given |
| `PSIBASE_VM_ENGINE` | `run.rs`, `prepare` | the engine, unless `--vm-engine`; one that is not built is an error when the node starts |
| `PSIBASE_DEBUG_SERVICES` | `run.rs`, `prepare` | service debugging, unless `0` or empty |
| `PREFIX`, `PSIBASE_DATADIR` | set by `main` before the config file is read | the installation and its `share/psibase`, for `$PSIBASE_DATADIR` in the file |
| any | the config file | `$NAME` in a value |

Not here because what reads them is not ported yet: `PSIBASE_WASMTIME_POOL`,
`PSIBASE_NATIVE_AOT_CACHE*`, `PSIBASE_SPECULATIVE_COMPILE_*`,
`PSIBASE_CALL_PROFILE` (the VM, plan T04/T10), and the copy of the whole
environment into `EnvRow`s (`load_environment`, the node's start).

### Files

`<database>/config` is the config file. If it does not exist, the options
are read from `<prefix>/share/psibase/config.in` (and the node copies that
file there when it starts; `psinode-rs` does not write anything). The
prefix is the directory of the executable, or its parent if that is `bin`
(`psinode-config::prefix`). `<database>/secrets` and `<database>/state` are
the node's (`rust/psinode-prover`, the storage task).

### The configuration document

`CombinedConfig::to_json_text()` is the `config` of the `HostConfigRow` the
node publishes: `{"host": {producer, pkcs11_modules, listen, tls,
http_timeout, service_threads, loggers}, "service": {argv, config}}`.
`service.config` has every config file key the node does not know, without
a leading `service.`, each as a list of its values.

Reading a document (`CombinedConfig::parse`, C++ `parseCombinedConfig`) is
PSIO's typed reader over structs named as in the C++, so the same members
are required (all but `http_timeout`, `argv` and the optional members of a
listen entry), unknown members are skipped, and the errors are PSIO's:
`host config: json: missing required member "listen" of PsinodeConfigJson`.

### Rewriting the config file

When a service writes the host configuration the node rewrites its file
(`CombinedConfig::rewrite_config_file`): `producer` (if any),
`pkcs11-module`, `listen`, `tls-*`, `http-timeout` (if any),
`service-threads` and every logger are set; `key`, `mount`,
`passphrase-file` and the `database-*` options keep their lines; service
options are set, in a `[service]` section if their name is one of the
node's; **every other key that was enabled is commented out** (the
`usage-*` options, `proof-timeout-ms`, `max-websockets`, `ui-events`, ...:
after the first change through x-admin they are back to their defaults at
the next start). A new key gets a comment line; an edit keeps the spelling
of a line whose value did not change.

When a key is added through the admin API the node writes all its keys as
`key = <ClaimKey JSON>` lines and leaves everything else as it is
(`rewrite_keys`).

## How to run

All commands from `rust/`.

```sh
# The tests, with the recorded data (no node):
perl -e 'alarm 900; exec @ARGV' cargo test -p psinode -p psinode-config
cargo clippy --no-deps -p psinode -p psinode-config --all-targets

# psinode-rs
cargo build -p psinode
target/debug/psinode-rs --help
target/debug/psinode-rs /tmp/some-database -l 8080 --host psibase.localhost | python3 -m json.tool

# The differential check against the C++ binary (about 20 minutes: it
# starts the C++ node some 400 times). Needs the build tree and Python 3.
cargo build -p psinode -p psinode-prover
perl -e 'alarm 1700; exec @ARGV' python3 psinode/capture/config_check.py \
    --build /Users/dlarimer/psibase-tokens2-build --out /tmp/psinode-rs-prover-cfgout \
    --time-limit 1680
cp /tmp/psinode-rs-prover-cfgout/{config-check.json,config-corpus.json,psinode-help.txt} psinode/fixtures/
# One entry, with everything it did:
python3 psinode/capture/config_check.py --build ... --out /tmp/x --only 'syntax: escapes' --verbose
```

`psinode-rs` prints one JSON object: `database`, `hostVersion`, `config`
(the document), and `options` (every option by name with the value the node
runs with; the passphrase and private keys are not printed).

The check makes a new `/tmp/psinode-rs-prover-*` directory; each entry runs
in its own subdirectory with the database `db`; the C++ node listens on the
unix socket `db/sock` there (and, for the entries about `--listen`, on free
high loopback ports); it is stopped through its `/shutdown` and killed by
PID if it has not exited; its database is deleted after each entry; the
script fails if a process naming the directory is left.

## How the C++ configuration is observed

There is no option of `psinode` that checks a configuration and exits. So:

* **Refused**: the C++ prints a message and exits with status 1 before it
  opens a database. A logger configuration that is refused is reported by
  Boost.Log's default sink on standard output; the check takes the message
  from there.
* **Accepted**: the node starts. The check asks x-admin for `GET /config`
  over the unix socket: the `host` object of the configuration document
  with x-admin's own three members (`p2p`, `hosts`, `peers`) beside it,
  which are compared with what x-admin's rules make of the `service`
  object `psinode-rs` prints (the rules are in the check,
  `xadmin_view`, from `packages/local/XAdmin/src/XAdmin.cpp:636-700`).
  The options that are not in the document are compared where the node's
  log shows them: `Mounting <host> at <mount>`, `Storage engine=psitri.big
  sync=<database-sync>`, `may grow to <N> MiB (database-max-size)`.
* **The node answers only for the host names it was given.** An entry that
  gives none gets `--host psibase.localhost` (both programs do); `-l
  db/sock` is added unless the entry lists the socket itself.
* **Accepted, and then the node fails** (a mount path that is not rooted, a
  TLS file that is not there, 2^64 − 1 service threads, `--debug-services`
  in this build): the options were read; what fails is a later subsystem.
  The entry names the text the C++ logs; `psinode-rs`, which starts
  nothing, accepts.
* **Rewrites**: `PUT /config` on x-admin (which turns its body into the
  document and writes the `HostConfigRow`), or `POST /native/admin/keys`;
  then the file the node wrote is read. `psinode-config-tool` is given the
  same document (the check does x-admin's transformation,
  `xadmin_document`) or the same keys, in the same directory, on the file
  the node started with.

Not observable this way, and so compared only by reading the code:
`proof-timeout-ms`, `max-websockets`, `socket-lag-budget`, `ui-events`,
`transaction-traces`, the `usage-*` options, `database-min-free-space`,
`database-template`, `passphrase-file`, `key` (the keys are compared in
`rust/psinode-prover`'s check through `/native/admin/keys`). For these the
check shows that both programs accept and refuse the same values with the
same messages; that the accepted value means the same is from the code.

## Results (run of 2026-12-02, `fixtures/config-check.json`)

No check failed. The corpus (`capture/config_corpus.py`) has 301 command
lines and config files and 125 changes of a running node's configuration.

**`--help`, `-h`, `--version`, `-V`**: the same text, on the same stream
(standard error), with the same exit status (1). 33 options, the same
names, value names, defaults and descriptions; no difference.

**Accepting and refusing**, 301 entries, the two programs agree on all:

| Entries | | Outcome |
|---|---|---|
| 59 | every option on the command line with a value that is not its default, in the forms it takes | 160 accepted by both in all |
| 28 | how a command line is read: prefixes, grouping, `=`, missing values, repeated options, unknown and positional arguments, `--` | |
| 35 + 28 + 10 | every option in the config file; the file's syntax (comments, quotes, escapes, `$VAR`, sections, CRLF, no final newline, an empty file, bytes that are not UTF-8, a config path that is a directory); command line and file together | |
| 61 | loggers: the documented examples, every sink type, every attribute, filters, formats, and 39 that are refused | |
| 53 + 14 | values that are refused, on the command line and in the file | 122 refused by both in all |
| 6 + 2 + 4 + 1 | the config files the repository uses (`config.in`, the Python harness's with its variations, the capture script's arguments); no config file (the template); environment variables; `--help` with an error | |

Of the 179 that the C++ option reader takes, 160 start a node; 15 are then
refused by x-admin because they carry a service option it does not know
(an unknown `--option`, a positional argument, an unknown config key);
4 fail in a subsystem when the node starts: a mount path that is not
rooted (2), a TLS file that is not there (1), `--service-threads -1` (1,
"vector": the node cannot make 2^64 − 1 threads). `psinode-rs` accepts
those 19: it reads options and starts nothing.

**The message**, when both refuse (122): the same text for 120. One is
OpenSSL's text for a key that does not parse (`openssl error:
error:1E08010C:DECODER routines::unsupported` against `invalid key:
malformed DER`); one is `--help` together with an error, where both print
the help.

**The effective configuration**, when both run (160):

| Compared | Equal |
|---|---|
| the `host` object of the configuration document (producer, PKCS #11 modules, every listen entry, TLS files, HTTP timeout, service threads, every logger with its type, filter, format and options) | 160 of 160 |
| `p2p`, `hosts`, `peers` as x-admin derives them from `service.argv` and `service.config` | 160 of 160 |
| mounts, from the node's log | 160 of 160 |
| `database-sync`, from the node's log | 148 of 148 (the entries whose logger shows the line) |
| `database-max-size`, from the node's log | 5 of 5 (the entries that set it) |

**Config files rewritten by the C++ node**, compared byte for byte with
`psinode-config-tool` on the same file and change: **83 of 83 identical**.

| Started from | Changes | Identical |
|---|---|---|
| `share/psibase/config.in` | written back unchanged; producer set and removed; service threads; HTTP timeout set (seconds, milliseconds) and removed; a listener added; hosts, peers, p2p; a logger's filter and format; a file logger added; the console logger removed and another added; TLS files; several at once | 15 |
| the Python harness's config | the same | 15 |
| a file with comments, disabled keys, trailing comments, odd spacing, repeated keys and two loggers | the same, and: a listener removed, the file logger changed, the file logger removed | 18 |
| the harness's config | 29 documents with unusual members: numbers as strings, an unknown member, IPv6 and HTTPS and several unix listeners, a negative and a zero timeout, logger names with dots, spaces and brackets, formats and filters with quotes, `#`, `$`, backslashes and a line break, hosts with such characters | 29 |
| each of the three | one key added, three keys added (`POST /native/admin/keys`) | 6 |

**Documents the C++ node refuses** (40: a member missing, a wrong type, a
number out of range, a bad listen entry, a bad logger): refused by both;
the text is the same for 35. The 5 others are refused by PSIO itself, whose
C++ and Rust implementations word them differently (`integer is not a
canonical in-range decimal` / `integer has a fraction or exponent`;
`expected a number` / `expected an integer`, `expected a number, found a
string`; `AccountNumber: not an account name` / `text form rejected the
value`).

Two changes are recorded as notes, not comparisons: `service_threads =
2^60` is accepted by the C++ node, which then dies applying it and does
not rewrite its file; a `hosts` list with a number is refused by x-admin
before the node sees a document.

**Offline** (`cargo test -p psinode`): the 301 entries and the 123 recorded
changes are replayed through the library against what the C++ did, with the
same counts.

## What differs from the C++

1. **`psinode-rs` starts nothing**, so everything a node does with an
   option after reading it is not there: opening the database, mounting,
   listening, loading TLS files and PKCS #11 modules, the secrets file,
   logging. The 4 "accepted, then the node fails" entries are this.
2. **Error texts that are not the node's own**: OpenSSL's (keys); PSIO's
   for a document, where its two implementations differ (5 cases above).
   The node's own texts and Boost's are the same.
3. **A logger configuration that is refused** is reported on standard error
   as the bare message. The C++ reports it through Boost.Log's default
   sink, on standard output, as `[time] [thread] [info]    message`. Both
   exit with status 1.
4. **Arguments that are not UTF-8** are read lossily (`U+FFFD`). The C++
   passes bytes through and fails when it writes the configuration document
   if one ends up there. For the config file this is reproduced (a value
   that is not UTF-8 in a service option, a logger, `listen`,
   `pkcs11-module` or a TLS option is "json: string is not valid UTF-8");
   for the command line it is not.
5. **Addresses** in `--listen` are read and written with the system's
   `inet_pton` / `inet_ntop`, as Boost.Asio does on this platform.
   Unverified on another platform, and for scoped IPv6 addresses.
6. **`http-timeout` and sizes with values that wrap 64 bits** follow the
   C++ arithmetic where it is defined (from reading the code; the corpus
   has no such value). A timeout with so many fraction digits that the
   divisor wraps to zero is refused here; the C++ would divide by zero.

## Found in the C++ (nothing changed)

1. **A change through x-admin drops settings from the config file.**
   `to_config` sets the options of the host configuration and keeps seven
   others (`key`, `mount`, `passphrase-file`, `database-cache-policy`,
   `database-sync`, `database-max-size`, `database-min-free-space`). Every
   other enabled key is commented out: `usage-*`, `proof-timeout-ms`,
   `max-websockets`, `socket-lag-budget`, `ui-events`,
   `transaction-traces`, `database-template`. After any `PUT /config` the
   node runs with them until it restarts and with their defaults from then
   on. (Visible in the harness's file: `usage-flush-interval = 1` becomes
   `# usage-flush-interval = 1`.) `main.cpp:1486-1494`.
2. **`PUT /config` with `http_timeout: -1`** (any negative number other
   than −1000000) is accepted and written as `http-timeout = -1 us`, which
   `psinode` then refuses to read ("the argument ('-1 us') for option
   'http-timeout' is invalid", checked): the node does not start again
   until the line is fixed by hand. `timeoutFromJson`, `main.cpp:253-258`.
3. **`PUT /config` with a huge `service_threads`** (2^60, as a string) is
   answered with 200; the node then logs `[error]: vector` and exits,
   without rewriting its file. One request by an administrator stops the
   node.
4. **Numbers wrap**: `--service-threads -1`, `--max-websockets -1`,
   `--usage-max-records -1` are accepted (`boost::lexical_cast` to an
   unsigned type); the first kills the node ("vector").
5. **`listen`, `key` and `tls-trustfile` on the command line hide the
   config file's** (they are not `composing()`), while `mount`,
   `pkcs11-module` and `usage-trusted-proxy` add up. A node started with
   `-l` for one more socket loses the listeners of its config file. This
   may be intended for `listen`; it is not said anywhere.
6. **A producer name that is not an account name is no producer**, silently
   (`AccountNumber{producer}`); `-p Alice` runs a node that produces
   nothing.
7. **x-admin stops the node for any option it does not know**, including a
   stray positional argument and a misspelt config key (`Producer = x`),
   with "Unknown option: ..." in the log. So unknown keys in a config file
   are never preserved by a rewrite: a node with one does not run.
8. Quotes in config file values are dropped wherever they are (`a"b"c` is
   `abc`), and a key in quotes (`"producer" = x`) is a service option named
   `"producer"`.
9. `--debug-services` on a new database failed once with "Invalid zip"
   while the node installed its local packages, and did not in two later
   runs of the same entry. Not investigated.

## Decisions made without the owner

* **Two crates**: this one (the program) and `psinode-config` (config file,
  loggers, prefix), in the `rust/` workspace; no dependency on the VM.
* **`boost::program_options` is ported**, about 700 lines, instead of using
  `clap`: prefixes of option names, the handling of unknown options, the
  order of checks and the texts are the interface, and `clap` has none of
  them the same. No new dependency: `libc` (already in the lock file) for
  `inet_pton` and friends.
* **`psinode-rs` prints the effective configuration as JSON on standard
  output and exits 0.** Nothing in the C++ corresponds to it; it goes when
  `run` runs a node.
* **`psinode-config-tool`** is a second binary of this crate for the check
  (apply a document, add keys). It is not for installation.
* **The crates' `rust-version` is 1.80**, above the workspace's 1.64.
* **The mount path rule** ("Mounted paths must be rooted") and the other
  start-up failures are left to the tasks that port those subsystems
  instead of being copied into the option reader.

## Not verified

* **x86-64 and Linux.** Everything ran on arm64 macOS.
* **The options whose value the C++ does not show** (list under "How the
  C++ configuration is observed"): same acceptance and messages, meaning
  from the code.
* **The plan's acceptance through a Rust node**: `test_config.py`,
  `test_shutdown.py`, and a change made through x-admin *of the Rust node*.
  There is no Rust node; the same things were checked through the C++ node
  and the library.
* **The raw `HostConfigRow`**: compared as x-admin shows it (the `host`
  object, and x-admin's reading of `service`), not as the stored row. The
  `service` object itself (`argv`, `config`) is therefore verified only
  through what x-admin derives from it.
* **Restart handling** (`main.cpp:2760-2810`: which command line arguments
  are kept when the node restarts itself after a change): `Options::
  command_line` keeps what is needed; the logic is not ported.
* **A config file changed by hand between two rewrites**, and files larger
  or stranger than the corpus's.
* **`--listen` with a scoped IPv6 address**, a path longer than the
  platform allows on Linux (the limit differs), and `https://` with a real
  certificate.

