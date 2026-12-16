# Configuration changes, restart and shutdown through x-admin

What the admin pages (`packages/local/XAdmin`, gofractally/psibase#2395) ask
of a node, how the C++ `psinode` answers, and what `psinode-rs` does
(`src/admin_config.rs`; gofractally/psibase#2389, gap 2). Where the two
differ on purpose it says **Rust:**.

## The path

x-admin is a wasm service on the node. It has no native call for any of
this: it writes a row of the node-local (subjective) database, and the
node reacts to the write.

| Request (host `x-admin.<host>`, administrator only) | x-admin (`XAdmin.cpp`) | Row | The node |
|---|---|---|---|
| `GET /config` | `readConfig`: the `host` member of the document, flattened, plus `p2p`, `hosts`, `peers` from its own `AdminOptionsRow` | reads `HostConfigRow` | nothing |
| `PUT /config` (JSON, the object `GET` gave, edited) | `writeConfig`: every member but `p2p`, `hosts`, `peers` goes to `host` as it came; those three go to `service.config` as `p2p`, `host`, `peer`; `service.argv` is not written | writes `HostConfigRow` | checks the row before it is stored; then applies it (below) |
| `POST /shutdown` `{"restart"?, "force"?, "soft"?}` | writes the arguments: `restart` = the node's unknown command-line arguments without `--admin-reset-passkey`, `soft`, `deadline` = now + 10 s (`force`: now) | writes `PendingShutdownRow` | stops; with `restart`, starts again (below) |

The reply to `PUT /config` is 200 as soon as the row is stored. The node
applies it afterwards; a config file that could not be written does not
reach the page (C++: nor the log).

The administrator is the unix socket, or a session of the admin passkey, or
a chain account in x-admin's list (`XAdmin::checkAuth`); none of that is
the node's.

## The document

`HostConfigRow::config` is JSON text:

```json
{"host": {"producer": "prod", "pkcs11_modules": [], "listen": [{"protocol": "http", "address": "0.0.0.0", "port": 8080}],
          "tls": {"certificate": "", "key": "", "trustfiles": []},
          "http_timeout": 4000000, "service_threads": 4,
          "loggers": {"stderr": {"type": "console", "filter": "Severity >= info", "format": "..."}}},
 "service": {"argv": ["--host", "psibase.localhost"], "config": {"p2p": "off", "host": ["psibase.localhost"], "peer": []}}}
```

The node writes it when it starts (from its options) and reads it when a
service writes it. No key and no passphrase is ever in it: `key` is not a
member (`tls.key` is a file name).

**The check before the write** (C++ `onValidateHostConfig`,
`parseCombinedConfig`): the row is PSSZ of a `HostConfigRow`, the document
reads as the structure above (every member of `host` but `http_timeout` is
required; unknown members are skipped), each `listen` entry is a listen
spec, `loggers` is a logger configuration. A row that fails is not stored
and the service's write fails with the reason, which x-admin answers the
`PUT` with.

**Rust:** also refused: a negative `http_timeout`, and more
`service_threads` than the store has sessions for. The C++ node stores
both and then fails (plan table: "`http_timeout: -1` and a huge
`service_threads` take the node down").

**Rust: what a document may not set.** A `pipe` logger runs its command
with `/bin/sh -c` as the node's user, and a `file` logger writes where it
is told. In `psinode-rs` both are the operator's, set in the config file
or on the command line. A document written by a service is refused
(`admin_config::refuse_over_http`) if it has a pipe logger the node does
not run under that name or with another command, or a file logger the
node does not have under that name or with another `filename` or `target`, or a
`local` logger (a unix datagram socket) the node does not have under that
name or with another `path`.
A logger of any of these kinds repeated as it runs is taken (its filter, format
and rotation may change), and so is its removal. The refusal is a **403**
whose text names the logger and the rule (`host config refused: logger
"x": ...`); nothing is stored, written or reloaded. (Every other refusal
of a document is the 500 of a failed service call, as in the C++.)

The C++ node has no such rule: `PUT /config` with a pipe logger runs the
command (`test_config.py`, `test_pipe_logger_set_over_http`, records it).
Whether pipe loggers and file paths may ever be set over HTTP is an open
question for the owner.

The document is given out without the commands of pipe loggers (C++
`to_json`), so what the admin page sends back has none. The C++ node then
fails every `PUT /config` on a node with a pipe logger ("Missing
command"). **Rust:** a pipe logger without a command gets the running
one's (`admin_config::with_running_commands`), so other edits work.

**Who may ask.** x-admin's `checkAuth`: the unix socket; over TCP, a
passkey session (or a chain admin account). A node with a TCP listener
does not start without a passkey or the password to enrol one, so
"loopback TCP on a node without a passkey" does not exist with these
packages. With no credential over loopback TCP, `GET /config`, `PUT
/config` and `POST /shutdown` are answered 401. A request whose `Host` is
not one of the node's names is not routed to x-admin at all (x-http
answers 302). The live phase asserts all of this.

## What a change does

**Where it runs (Rust).** The check runs on the thread that executes
x-admin's write (it reads the document, touches no file). The apply (the
file with its flushes, the loggers) runs on a thread of its own,
`psinode-rs-config`, not on the node thread that applies blocks; a restart
waits for it. The producer name is taken by the node thread from a flag.
One thing is still paid by whoever logs: `logging::configure` drops the
replaced loggers while it holds the log's lock, and stopping a replaced
pipe logger can take up to a second (`logging.rs`, not changed here).

| Option | C++ | Rust |
|---|---|---|
| `loggers` | replaced live (`loggers::configure`) | replaced live, only if they changed (`admin_config::reload_loggers`); loggers that cannot be started leave the old ones running, and it is logged |
| `http_timeout` | live (the idle timeout of connections) | live (`psinode-http`, as before) |
| `producer` | live (`set_producer_id`) | live (`admin_config::take_producer_change`, read by the node thread after each turn of its loop) |
| `service_threads` | live (`tpool.setNumThreads`) | **at restart**: they are the HTTP threads and the run queue's workers, made when the server starts |
| `listen` | stored in `http_config->listen`, which nothing reads again: **at restart** | **at restart** (`admin_config::reload_listeners` is the one marked place for a live reload; see "Listeners") |
| `tls` | stored in variables: at a soft restart, or a restart | at restart |
| `pkcs11_modules` | live (modules loaded and unloaded) | at restart (hardware keys are not wired into the node: gap 8) |
| `service.config` (`p2p`, `host`, `peer`) | x-admin's and x-peers' own rows: live | the same services: live |
| the config file | rewritten | rewritten |

What applies at a restart is logged when the change is made ("... changed:
written to the config file; it applies when the node restarts").

## The config file rewrite

`<database>/config` is read, edited and written (`ConfigFile`, the same
editor in both nodes: `libraries/psibase/native/src/ConfigFile.cpp`,
`psinode-config/src/config_file.rs`).

* **The document's options** are set to the document's values:
  `producer`, `pkcs11-module`, `listen`, `tls-cert`, `tls-key`,
  `tls-trustfile`, `http-timeout`, `service-threads`, every
  `[logger.<name>]` section, and each key of `service.config` (at the top
  level, or in `[service]` if its name is one of the node's own).
  A line whose value did not change keeps its spelling; a changed value
  replaces the line where it stands; a new option is added at the end of
  its section with a one-line comment; values of a repeated option
  (`listen`, `host`, `peer`) are matched one by one, kept in the
  document's order, and those the document no longer has are removed.
* **An option of the document that the document no longer has** (no
  producer, a logger that was removed) is commented out (`# producer =
  prod`), and a `[logger.x]` section left with no key is removed.
* **Every other line stays as it is**, in its place: comments, blank
  lines, commented-out options, the options that are read only when the
  node starts (`key`, `mount`, `database-*`, `usage-*`, `ui-events`,
  `transaction-traces`, `proof-timeout-ms`, `max-websockets`,
  `socket-lag-budget`, `consensus-record-wait-*`, `health-*`, the thread
  options of psinode-rs, ...), and **keys nobody knows**. The order of the
  file does not change.

  This is the fix of the first rewrite fault, in both nodes
  (`ConfigFile::keepIf`, `PsinodeConfig::isDocumentKey`). Before it the
  rewrite kept eleven options by name and commented out everything else
  that was enabled: one change on the admin page turned off `usage-*`,
  `ui-events`, `transaction-traces` and the rest at the next start.
* **A key nobody knows** (not the node's, not `p2p`, `host`, `peer`) no
  longer stops the node: x-admin logs "Unknown option in the config file:
  <key> (ignored; the line is kept)" at `warning` when the node starts
  (`XAdmin::startSession`; a Rust node without services says it itself).
  This is the fix of the second fault, in the service both nodes run and
  in `psinode-options` (`AdminOptions`). An unknown *command-line*
  argument still stops the node ("Unknown option: --x"): that is a typo
  of the moment, not a line a later version or the other node wrote.
* Secrets: the only secret a config file holds is `key` (a private key in
  the clear, written by `POST /native/admin/keys`). The rewrite does not
  read its value into the document and leaves the lines as they are.
  Nothing here writes a key or a password anywhere.

**How it is written.** C++: `std::ofstream out(path)` over the file, no
check; a node that stops in the middle leaves a short or empty config
file. **Rust:** `psinode_config::atomic::replace_file`: the new text goes
to `.config.tmp.<pid>` in the same directory with the old file's
permissions, is flushed (`fsync`), renamed over the config file, and the
directory is flushed; a symbolic link is followed. On any error the file
is as it was, the temporary file is removed, the error is logged, and the
node does not count the configuration as written (see the restart). A
rewrite that would not change a byte is not written.

## Shutdown and restart

`POST /shutdown` with no `restart`: the node stops listening, finishes the
requests it has, closes its peers and exits with status 0, "Shutdown" its
last record. C++: connections that are not done at `deadline` are dropped.
**Rust:** the stop has its own fixed limit (`run::SHUTDOWN_LIMIT`, 2 s)
whatever `deadline` and `force` say.

With `restart`: the node stops the same way and then **replaces its own
process**: `execvp(argv[0], database, arguments...)`, the same pid, no
supervisor involved and no exit code for one. Both nodes log "Restart"
first. If the exec fails the C++ exits with status 0 and no word;
**Rust:** says why on standard error and exits with status 1.

The arguments of the new process are the command line it was started
with, filtered, then the arguments of the request:

| Argument | C++ | Rust |
|---|---|---|
| `--key` | dropped if a key was added through the key endpoint (the file has every key) | the same (decided by comparing the file's `key` lines with those at start) |
| `--skip-consensus-record-wait` | dropped | dropped |
| what the node does not know (`--host`, `--peer`, `--p2p`, `--admin-reset-passkey`) | dropped; x-admin gives them back in the request unless the configuration was written through it (then the file has them), never the passkey reset | the same |
| after a configuration change: the document's options (`-p`, `-l`, `--tls-*`, `--pkcs11-module`, `--http-timeout`, `--service-threads`) | dropped (the file has the new values) | dropped |
| after a configuration change: every other option (`--database-sync`, `--database-max-size`, `--mount`, ...) | **dropped too**, although no rewrite puts them into the file | **kept** |

`"soft": true` (not sent by the admin page): the C++ runs `run()` again in
the same process, re-reading the config file but not reconfiguring the
loggers. **Rust:** a soft restart is a restart (a new process image); it
is logged as "Soft restart (a new process, ...)".

**Rust:** after a rewrite that failed, the document's options are *not*
dropped from the command line: the node restarts with what it was started
with rather than with a file that does not have the change.

## Listeners

Not reloaded live, in either node. `listen` is written to the config file
and the listeners are opened from it at the next start; the admin page
says "Changing ports requires a restart". In `psinode-rs` the place for a
live reload is one function, `admin_config::reload_listeners`, which today
logs what a restart will do. It is left there because the HTTP server's
sockets, sessions and timers are being moved off the block thread
(gofractally/psibase#2277, `claude/http-off-main-2277`).

## The node's own addresses (`/native/...`)

The node answers `/native/...` itself, after the services have left the
request unanswered. Who may ask is x-admin's to say, and it says so of
one request: once its check has passed it writes an `AdminSocketRow`
(native table 27, `nativeSession`) naming the request's socket. The row
is a message: the node takes it only from the local service x-admin's
code, marks the socket, and stores nothing. A request has a socket of its
own, so the mark is that request's and no other's (an upgrade to a
WebSocket is the same request).

A `/native/...` request whose socket carries no mark is answered `401
Not authorized`, whatever the reason nobody said so: x-admin not
installed, not registered with x-http, or not asked. A node without the
node-local services has a small endpoint of its own on its UNIX sockets
(`src/status.rs`: status and state checksum); it answers on a test node
(`--insecure-test-mode`) and `401` on any other.

`psinode-native/src/native_functions.rs` (`apply_admin_socket`),
`psinode-native/src/socket.rs` (`said_admin`), `psinode-http/src/
handle_request.rs` (`handle_native_request`); test
`native_endpoints_need_x_admin_to_say_so` in
`psinode-http/tests/robustness.rs`.

## Where it is in psinode-rs

| | |
|---|---|
| `src/admin_config.rs` | the check, the apply, the restart arguments, the exec; the hooks (`AdminConfig::install`) |
| `psinode-config/src/atomic.rs` | the file replacement |
| `psinode-config/src/config_file.rs`, `psinode-options/src/config.rs` | `keep_if`, `is_document_key`, `rewrite_config_file` |
| `psinode-options/src/options.rs` | `AdminOptions::unknown_keys` |
| `psinode-http`: `HttpConfig::validate_host_config`, `on_host_config`, `on_shutdown` | where the hooks are called from |
| `src/main.rs`, `src/run.rs` | the restart after the node has stopped; the producer name |

## Tests

* `cargo test -p psinode-config` (`atomic`, `config_file`), `-p
  psinode-options` (`config`, `options`, the recorded corpus of the C++
  node's rewrites), `-p psinode --lib admin_config`.
* `libraries/psibase/native/tests/ConfigFileTests.cpp` (ctest
  `ConfigFileTests`).
* `programs/psinode/tests/test_config.py` (ctest `psinode_test_config`):
  the two faults and a restart against a running node. It takes
  `--psinode`, so the same file runs against either node.
* `live/admin_config_live.py` (ctest `rust-node-live-admin-config`): a
  running `psinode-rs`, a logger and a setting changed, a refused
  document, a restart, a shutdown.

## The node-local packages follow the build

The node-local services (`x-admin`, `x-http`, `x-packages` and the rest of
the template) are the node's own, and every start brings them to the
packages in `<prefix>/share/psibase/packages` before the node serves:

- A package whose file is the one the node installed stays. Any other is
  installed over what is there: code, registrations, files (a file the new
  version does not have is removed), manifest. What the services keep in
  their tables is not touched. The log names each package that is brought
  to the build.
- All of it is one write. If a package cannot be read or installed, the
  database is as it was, the reason is the last line on standard error,
  and the node ends with status 1 without listening.
- A build whose package has a LOWER version than the installed one is
  older than the database: the node refuses to start. Setting
  `PSINODE_RS_LOCAL_PACKAGES_GO_BACK=1` installs the older packages all
  the same; the older services then read what the newer ones wrote.
- Packages an administrator installed beside the template are left alone.

The node's record of what it installed is `LocalBuildRow` (native table
28, `nativeSubjective`, at the key `local_build_key`): name, version, the
IPFS handle of the file, and the files of each package. A database whose
record was written by a build from before the handle (those kept a sha256,
at the key of the table and index alone) is not read and not installed
over: the node says "the record of this node's local packages was written
by an earlier build and cannot be read by this one: start this build on a
new database", ends with status 1 without listening, and writes nothing.
A database from before the record was kept gets every package of the
build once, at its first start on a build that keeps it.
