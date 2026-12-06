# Mounts and `readFile`

What a node lets its services read from the host's disk, in the C++ node
(`psinode`) and in the Rust node (`psinode-rs`), and where the Rust node is
stricter on purpose. Tracking: gofractally/psibase#2389, gap 5.

Code: C++ `libraries/psibase/native/{include/psibase/Mount.hpp,src/Mount.cpp}`,
`NativeFunctions::readFile` (`NativeFunctions.cpp`), `programs/psinode/main.cpp`
(`MountArg`, "Mounting"). Rust `psinode-native/src/mount.rs`,
`native_functions.rs` (`read_file`), `psinode/src/mounts.rs`.

Tests: the list both nodes are tested against,
`libraries/psibase/native/tests/mount-cases.json` (C++ `MountTests.cpp`
"shared mount cases"; Rust `psinode-native/tests/mount.rs`); the rest of
`tests/mount.rs`; live, `psinode/live/mounts_live.py` (ctest
`rust-node-live-mounts`).

## What it is for

A node-local service (`x-admin`, `x-basic`, ...) runs in wasm and has no file
system. `readFile(path)` is the one way it reads a host file, and a *mount* is
what makes a host directory (or file) readable that way. Nothing is readable
that is not under a mount. Two things use it today:

* `x-admin` serves `GET /packages/<name>.psi|.json` from
  `$PSIBASE_DATADIR/packages/<name>` (`XAdmin.cpp`, the admin page's package
  list and installs). The default config file (`programs/psinode/config.in`) and
  the test harness's (`programs/psinode/tests/psinode.py`) both have
  `mount = $PSIBASE_DATADIR/packages` for it.
* `x-basic` reads the file named by the environment variable
  `PSIBASE_PASSWD_FILE` when the node starts (`XBasic.cpp`): lines
  `user:bcrypt-hash`, for HTTP Basic authentication of administrators. The
  operator has to mount the directory it is in.

No package under `packages/local` serves a host directory in any other way.

## Configuration (the same in both nodes)

* `--mount hostpath[:mountpath]` on the command line, `mount = ...` in the
  config file, any number of times; the two add up (command line first). Not
  among the options the admin page can change, and kept as it is when the
  node rewrites its config file.
* Split at the first `:`. Without one the mount path is the host path, as it
  was written: services then read the file under the name it has on the host.
* `$PSIBASE_DATADIR` and `$PREFIX` in the config file are the installation's
  (`<prefix>/share/psibase`, `<prefix>`).
* The host path is made canonical when the node starts (links resolved). A
  relative one is relative to the directory the node was started in, not to
  the config file. It may be a directory or a single file.
* The mount path must begin with `/` and have no `.` or `..` component. It is
  not looked up on the host: it is a name in a tree only services see. Mounts
  may be nested (`/a` and `/a/b/c`); the same mount path given twice names the
  last host path.
* A mount that cannot be made (the host path does not exist, the mount path
  is not rooted) ends the start of the node with status 1, after the log line
  `Mounting <hostpath> at <mountpath>`. So does `--mount x` with a relative
  `x` (its mount path is then relative).
* There is no default mount in the program: without the config line nothing
  is readable.

## Who may call `readFile`

Both nodes, the same three checks, each an abort of the calling service:

1. only in subjective execution (an HTTP request, a callback, `startSession`):
   never in a transaction or a block ("Files are only available during
   subjective execution"). The result therefore never reaches consensus;
2. the service's code row has the privileged flag;
3. the service is node-local (`ExecutionContext::isLocal`: installed in the
   node's own database, the `x-` services) ("Service is not allowed to read
   files").

Every privileged local service sees every mount: there is no mount per
service. What confines a service is what it was written to ask for.

## What is returned

`readFile(path, len) -> u32`: the size of the file, with its bytes as the
result of the call (`getResult`), or `-1` (`u32::MAX`) and an empty result.
There is one failure, `-1`, for everything: not found, not allowed out of a
mount, not a file, too large, an I/O error. No content type, encoding or
modification time: the node returns bytes, and `x-admin` picks the content
type from the name (`.psi`, `.json`; it answers nothing else, and refuses any
target with `/.` in it before it asks).

Nothing is cached, in either node: every call opens and reads the file as it
is then. A file replaced, removed or put back between two requests is served
as it is at the second.

## How a path is resolved (both nodes)

The path must begin with `/` and have no NUL. Empty components and `.` are
dropped. The components are walked from the root of the tree of mount paths:

* below a mount point the walk follows the host's directories, each opened
  relative to the descriptor of the one before, never through a symbolic link;
* a component that is the next part of a nested mount path enters that mount
  (whatever the outer mount has under the same name must not be a file);
* a symbolic link is read and resolved by the node, not by the kernel: a
  relative one continues from the directory it is in; an absolute one must name
  something under the *host path* of a mount (compared as text with the
  canonical host paths, the longest first) and continues in that mount. A `..`
  in a link's value that would climb out of the mount it is in fails. At most
  64 links per path;
* `..` is answered from the descriptors already held, never asked of the
  kernel.

## Stricter than the C++ (Rust, on purpose)

| | C++ node | Rust node |
|---|---|---|
| `..` in the path a service gives | allowed; stops at the root (`/../../one` is `/one`) | refused |
| a symbolic link as the **last** component | opened with a plain `openat(O_RDONLY)`: the kernel follows it **anywhere on the host** (`Mount.hpp`: "A symlink to a regular file may be read regardless of its target") | resolved like every other link: read only if it leads to a file inside a mount |
| what the last component may be | anything `open` opens; a directory then fails at `read`; a FIFO blocks the thread in `open` until someone writes to it; a device is read | a regular file only; opened with `O_NOFOLLOW \| O_NONBLOCK \| O_NOCTTY`, then `fstat` on the descriptor |
| a FIFO as a directory component (macOS) | `open(O_RDONLY \| O_SYMLINK)` waits for a writer | opened only as a directory (`O_DIRECTORY`): fails at once |
| size | below 4 GiB | at most 64 MiB (`mount::MAX_FILE_SIZE`) |
| a file that changes length while read | reads the length `fstat` gave: a file that grew is cut, one that shrank fails | read to its end; refused if it outgrew the limit |
| the mounted host directory replaced by a link after the start | followed | not followed (the path was canonical when mounted) |

Everything else is the C++ resolution, state for state. The shared list has 77
paths; in 11 of them the C++ node reads a file and the Rust node refuses (5 for
`..`, 6 for a last link that leaves the mounts), and in none is it the other
way round: both tests fail if that count changes.

Check and use are one step in the Rust node: nothing is decided about a name
and then opened by that name again. A directory is entered by opening it with
`O_NOFOLLOW` (if it is a link now, the open fails); the file is opened with
`O_NOFOLLOW` and its type is read from the descriptor that will be read from;
a link's value is only text the node resolves itself. `tests/mount.rs`
(`an_entry_swapped_for_a_link_while_it_is_read`) swaps an entry between a
file and a link out of the mount while it is read.

What neither node defends against: a hard link to a file outside (the file
*is* in the mount then); a directory moved out of the mounted tree while a
descriptor on it is held (the walk continues in it); a host path whose parent
directories are changed after the start (the mount is reopened by its path).
All three need write access to the host directories, which the operator
gives or does not.

## Which thread reads, and for how long

The same in both nodes: `readFile` is a synchronous native function, so the
file is opened and read on the thread that runs the calling service, and the
service waits. The contract leaves no room to read elsewhere without changing
the service interface (the call returns the size).

That thread is never one executing a block or a transaction (check 1 above).
In the C++ node it is a thread of the wasm pool for an HTTP request, and the
node's main thread for `startSession`. In the Rust node it is one of the
`service-threads` for a request it can answer there, and the node thread
(which also applies blocks) for `startSession` and for a request that had to
be run on it.

What bounds the wait in the Rust node: only regular files are read, none is
waited for at `open`, and at most 64 MiB is read. What does not: a regular
file on storage that stalls (a network file system) holds the thread until
the kernel returns; no time limit of the node interrupts a system call. The
C++ node has the same exposure and, in addition, the FIFO.

## The Rust node's table

One per process (`psinode_native::mount::install`), set by the program that
runs the node before it runs a service: `psinode-rs` (`main.rs`) and
`psibrowser` (`node.rs`), through `psinode::mounts::install`. The C++ node
has it in `SharedState`/`SystemContext` (`mountpoints`). `psitest-rs` installs
none, like the C++ `psitest`: there `readFile` returns `-1`.

## x-basic's password file

`PSIBASE_PASSWD_FILE` names a file of `user:hash` lines (bcrypt only). `x-basic`
reads it once, in `startSession`, through `readFile`, so it must be under a
mount; if it cannot be read the service logs `Failed to read password file ...
HTTP Basic Authentication will not be available.` and nobody is authenticated
by password. The rows go to a session table (gone when the node stops).

The Rust node runs the same service. With the rules above the file must be a
regular file reached without leaving the mounts: a link to a password file
kept elsewhere, which the C++ node reads, is refused, and the log says so.

Two things about it are the service's, not the node's, and are in the review
log rather than changed here: the hashes are a secret kept at rest in a plain
file the node is pointed to by an environment variable; and after the first
successful login `x-basic` stores the **clear password** in its session row
(`XBasic.cpp`, `row->password = auth->password()`) so that later requests
skip bcrypt.
