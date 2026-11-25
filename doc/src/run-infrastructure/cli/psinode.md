# psinode

## NAME

psinode - The psibase blockchain server

## SYNOPSIS

`psinode` *database* [`-l` *port*] [`-p` *name*] [`-o` *host*] [*options*]\.\.\.

## DESCRIPTION

`psinode` runs a chain. It can optionally be a producer or a non-producer node on a chain. It also optionally hosts an http interface which provides RPC services, GraphQL services, and hosts web UIs. On-chain services define most of the http interface.

*database* is a directory which will contain the chain database. `psinode` creates it if it does not already exist. The database directory must come before any other options.

## OPTIONS

### General options

- `-l` *interface*, `--listen` *interface*

  Accept connections on *interface*. The argument can be any of the following:

  - A port number: Listens on `0.0.0.0` with the specified port
  - An IP address: Listen on port 80 on the given interface
  - An IP address and port separated by a colon: *ipv4*`:`*port* or `[`*ipv6*`]:`*port*
  - An `http` or `https` URL: The host component must be an IP address. All components other than the host and port must be empty. `https` requires `--tls-cert` and `--tls-key` to be provided.
  - A filesystem path: Listens on a local socket

  This option can be used more than once to listen on multiple ports. If it appears in both the command line and the config file, however, any instances in the config file will be ignored. The default config file template uses port 8080.

- `-p` *name*, `--producer` *name*

  Produce blocks using the given producer name. It will not start production on an empty chain until you boot the chain. psinode will only produce blocks when it is this producer's turn according to consensus. Multiple distinct nodes must not use the same producer name. If the producer has an associated key, the server must have access to the corresponding private key, either by `--key` or though an unlocked PKCS #11 token.

- `-o` *hostname*, `--host` *hostname*

  Enable the service http interface. Its argument is a domain name which supports virtual hosting. e.g. if it's running on your local machine, use `psibase.localhost`. This argument allows on-chain services to handle HTTP requests. It can be specified multiple times. Arguments passed on the command line override those in the config file. HTTP requests that do not match any host will be redirected to the first host.

- `-k` *private-key*, `--key` *private-key*

  Use this private key to sign blocks. Any number of keys may be provided, but only the one that matches the public key corresponding to the producer name will be used.

- `--passphrase-file` *filename*

  Provides a passphrase that will be used to encrypt secrets stored by the node. The passphrase can also be passed in the environment variable `PSIBASE_PASSPHRASE`. If no passphrase is provided, secrets will not be stored and will be discarded when the server exits.

- `--pkcs11-module` *filename*

  Loads a PKCS #11 module from *filename*. The server will be able to sign blocks using keys from the module. The tokens that the module provides must be unlocked using the HTTP API before they can be used. This option can appear any number of times.

- `--mount` *directory*[:*mountpoint*]

  Allows privileged node-local services to read files from a directory. If a mountpoint is provided, it determines the path that services use to access it. Otherwise the service paths will be the same as the host paths. The mountpoint must be an absolute path. This option may be specified any number of times. This option is not available over the [HTTP API](../../default-apps/x-admin/http-endpoints.md#server-configuration).

- `--service-threads` *num*

  The number of threads that run async actions posted by services.

- `--database-template` *local-package*

  When creating new database, the package and all its dependencies will be installed. If the database directory already exists, this option will have no effect.

- `--debug-services`

  Runs services with debugging support. When a call to a service fails, the node logs the WebAssembly functions the service was in, innermost first, as a warning. Compiled services are also registered with a debugger attached to `psinode` (`gdb`, or `lldb` after `settings set plugin.jit-loader.gdb.enable on`), by function name. For a service that carries debug information (DWARF), the logged frames also give the source file and line, and a debugger can set breakpoints by file and line.

  Known limits:
  - File and line are available for services that run under the default (non-strict) float profile. That is every deployment in a chain booted from this tree: `defaultVmVersion` is the performance profile, and SetCode applies the chain default when a deployment asks for version 0. Code explicitly deployed at the strict version gets function names only.
  - A node started with `PSIBASE_WASMTIME_STACK=rewrite` gets function names only, for every service.
  - The innermost frame of a stack overflow is reported at the first line of its function, because the stack budget is checked at function entry.
  - An `unreachable` can be reported one line early.
  - Local variables are not readable in a debugger.

  This is a setting of the node and not of the chain: a node that debugs computes exactly what the other nodes compute, so one node of a network can turn it on. It makes services slower to compile and to fail. It needs the wasmtime execution engine, is only read from the command line, and can also be turned on with the environment variable `PSIBASE_DEBUG_SERVICES=1`.

### P2P Network Options

- `--p2p`

  allows external nodes to peer to `psinode` over its http interface at `x-peers.<host>/p2p`.

- `--peer` *url*

  tells psinode a peer to sync with. This argument can appear any number of times.

### HTTP Server

- `--http-timeout` *seconds*

  tells psinode how long to wait before closing an idle connection. The value is in seconds unless it has an explicit unit symbol. A value of `inf` means that connections will never time out.

### TLS Options

- `--tls-cert` *file*

  A file containing the certificate chain that the server will use. The key must be specified as well using `--tls-key`. This certificate will be used both as a server certificate for incoming https connections and as a client certificate for outing p2p connections using https. The certificate should be a wildcard certificate, valid for both *host* and \*.*host*.

- `--tls-key` *file*

  The private key corresponding to `--tls-cert`

- `--tls-trustfile` *file*

  This file should contain trusted root certification authorities used to verify certificates. If it is not provided a system dependent default will be used.

### Configuration File

Options can also be specified in a configuration file loaded from *database*`/config`. If an option is specified on both the command line and the config file, the command line takes precedence. When a new database is created, a default config file will be created.

The configuration file also controls [logging](../administration/logging.md).

Environmental variables, double quotes, and backslash escapes can be used in the value of most options. `psinode` adds some variables to its environment:
- `PSIBASE_DATADIR`

  The directory containing data files used by `psinode`.  Usually `<install-prefix>/share/psibase`.
