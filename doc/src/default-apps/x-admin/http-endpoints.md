# HTTP Endpoints

The HTTP API allows access to `x-admin` for scripts and UIs. Most APIs use JSON (`Content-Type` should be `application/json`).

| Method | URL                          | Description                                                                             |
|--------|------------------------------|-----------------------------------------------------------------------------------------|
| `GET`  | `/services/*`                | Returns the wasm for a local service                                                    |
| `PUT`  | `/services/*`                | Sets the wasm for a local service                                                       |
| `GET`  | `/admin_accounts`            | Returns a JSON list of all on-chain accounts that are authorized to administer the node |
| `POST` | `/admin_accounts`            | Adds or removes the account from the set of administrator accounts for the node.        |
| `POST` | `/admin_login`               | Returns a token to authenticate as `x-admin` to other services.                         |
| `GET`  | `/native/admin/status`       | Returns status conditions currently affecting the server                                |
| `POST` | `/shutdown`                  | Stops or restarts the server                                                            |
| `POST` | `/native/admin/push_boot`    | Begins booting the chain                                                                |
| `GET`  | `/native/admin/keys`         | Returns a JSON array of the public keys that the server can sign for                    |
| `POST` | `/native/admin/keys`         | Creates or imports a key pair                                                           |
| `POST` | `/native/admin/keys/prove`   | Proves that the server holds the key of a claim, for an account                         |
| `GET`  | `/native/admin/keys/devices` | Lists available cryptographic devices                                                   |
| `POST` | `/native/admin/keys/unlock`  | Unlocks a cryptographic device                                                          |
| `POST` | `/native/admin/keys/lock`    | Locks a cryptographic device                                                            |
| `GET`  | `/config`                    | Returns the current [server configuration](#server-configuration)                       |
| `PUT`  | `/config`                    | Sets the [server configuration](#server-configuration)                                  |
| `GET`  | `/native/admin/perf`         | Returns [performance monitoring](#performance-monitoring) data                          |
| `GET`  | `/native/admin/log`          | Websocket that provides access to [live server logs](#websocket-logger)                 |


The [x-peers](../../default-apps/x-peers.md#http-endpoints) service also provides some endpoints for node admins.

## Local services

`/services/<name>` allows `GET`/`PUT` access to local service wasms. The `Content-Type` should be `application/wasm`.

## Managing access

`GET` `/admin_accounts` returns a JSON list of all on-chain accounts that are authorized to administer the node.

`POST` to `/admin_accounts` adds or removes an account from the list of administrators. An account on the list that its owner froze (`accounts::ownerFreeze`) stays on it and is no admin at any request while it is frozen; the short-lived token the admin page was given for it ends with the freeze. What it did as an admin before stays (an account it appointed, a setting it changed, code it set with `PUT /services/*`, a key it had the node make or import with `POST /native/admin/keys`), and a stream it opened at `/native/admin/log`, `/native/admin/rs/state-delta-stream` or `/native/admin/health/stream` goes on until the connection closes. So does a token of `POST /admin_login` that it took before: given to a request with no passkey session, that token names `x-admin` and no account and lasts 30 days, and nothing at the node ends it sooner. It still reads `transact`'s `/stats` and the events service's `/sql`. It changes no setting as long as `x-admin` is not on this list: the list takes any name, and with `x-admin` on it the token passes the admin check as that account.

| Field     | Type    | Description                                    |
|-----------|---------|------------------------------------------------|
| `account` | String  | An account name                                |
| `admin`   | Boolean | Whether the account should be an administrator |

## Server status

`/native/admin/status` returns an array of strings identifying conditions that affect the server.

| Status       | Description                                                                                                                                                                                                                                                                                                                                                                  |
|--------------|------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| `"slow"`     | `psinode` was unable to lock its database cache in memory. This may result in reduced performance. This condition can be caused either by insufficient physical RAM on the host machine, or by a lack of permissions. In the latter case, the command `sudo prlimit --memlock=-1 --pid $$` can be run before lauching `psinode` to increase the limits of the current shell. |
| `"startup"`  | `psinode` is still initializing. Some functionality may be unavailable.                                                                                                                                                                                                                                                                                                      |
| `"shutdown"` | `psinode` is shutting down. Some functionality may be unavailable.                                                                                                                                                                                                                                                                                                           |
| `"consensus-record-wait"` | The producer this node runs as has no consensus record on its chain: it signs nothing (no blocks, votes or confirmations) until a wait of 5 to 10 minutes from its start is over. The node's log says how long is left, once a minute. Starting the node with `--skip-consensus-record-wait` ends the wait; only do that if the producer has signed nothing that is still undecided. |

`POST` to `/shutdown` stops or restarts the server. The `POST` data should be JSON with any of the following options:

| Field     | Type    | Description                                                                                                                                                                                                                     |
|-----------|---------|---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| `restart` | Boolean | If set to `true`, the server will be restarted                                                                                                                                                                                  |
| `force`   | Boolean | If set to `true`, the server will close all connections immediately without notifying the remote endpoint. Since this includes the connection used to send the shutdown, a request with `force` set may not receive a response. |
| `soft`    | Boolean | Applies to restarts only. If set to `true`, `psinode` will keep the current process image.                                                                                                                                      |

## Booting the chain

The `POST /native/admin/push_boot` endpoint can be used manually in conjunction with the [transact service](../transact.md#push-transaction) to perform a custom boot sequence.

The body of the `POST /native/admin/push_boot` request contains a list of transactions that will each be executed in order in the first block. It must have `Content-Type: application/octet-stream` and be a PSSZ encoded `Vec<SignedTransaction>`. The first transaction is a special transaction known as the genesis transaction. The genesis transaction uploads the core services to the blockchain and it is not permitted to do anything else.

A typical boot sequence contains more configuration than is able to fit in a single block. To understand how such a boot sequence is accomplished, see the description of [SystemService::Transact::startBoot].

## Key ring

`GET` on `/native/admin/keys` lists the public keys that the server can sign for.

| Field     | Type   | Description                                                                                       |
|-----------|--------|---------------------------------------------------------------------------------------------------|
| `service` | String | The name of the service that verifies signatures made with this key                               |
| `rawData` | String | A hex string containing public key information. The interpretation depends on the verify service. |

`POST` to `/native/admin/keys` creates or uploads a new key pair. It returns the corresponding public key.

| Field     | Type   | Description                                                                                                                                                         |
|-----------|--------|---------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| `service` | String | The name of the verify service                                                                                                                                      |
| `rawData` | String | A hex string containing private key information. The interpretation depends on the verify service. If `rawData` is not present, the server will generate a new key. |
| `device`  | String | The id of the cryptographic device which will hold the new key. The device must be unlocked.                                                                        |

Each verify service handles one kind of key, so `service` also selects the kind of key: `verify-k1` for secp256k1, and `verify-r1` or `verify-br1` for secp256r1 (P-256). A new key is generated on that curve, and an uploaded key is refused unless `service` is one of the verify services for it. A key signs for any verify service allowed for it, whichever one it was added with.

`POST` to `/native/admin/keys/prove` proves that the server holds the key of a claim, for an account that registers the key as a candidate's block key.

| Field     | Type   | Description                                                        |
|-----------|--------|--------------------------------------------------------------------|
| `account` | String | The account the proof is for                                       |
| `claim`   | Object | The claim: `service` and `rawData`, as `GET` on `/native/admin/keys` lists them |

The server makes the digest itself: the SHA-256 of the ASCII text `psibase:candidate-key:v1`, the account's number as 8 bytes (least significant first) and the packed claim. It signs the digest with the key as it signs anything for the claim's verify service, so the service accepts the digest, the claim and the proof. It signs nothing the caller hashed. The reply has `account`, `claim`, `digest` and `proof`. `digest`, `proof` and the claim's `rawData` are hex with upper-case letters (`A` to `F`), two digits a byte, no prefix. A server that does not hold the key answers 404, "this node holds no key for that claim". A body that is not the request is answered 400 with a text that names the member that is missing or is not of its type, as `missing required member "claim"`; a member the request does not have is ignored. Two calls for the same account and claim may return different proofs: the Rust node signs deterministically and returns the same bytes each time, another node need not. Any proof that the claim's verify service accepts for the digest is right, and a caller must not compare proofs, with each other or with a stored one. `doc/consensus/vectors/candidate-key.json` has one proof with everything that goes into it.

`GET` on `/native/admin/keys/devices` lists available cryptographic devices that can store keys.

| Field      | Type    | Description                                          |
|------------|---------|------------------------------------------------------|
| `name`     | String  | The human readable name of the device                |
| `id`       | String  | An opaque string that uniquely identifies the device |
| `unlocked` | Boolean | `true` if the device is currently unlocked           |

`POST` to `/native/admin/keys/unlock` unlocks a cryptographic device. If [persistent secrets](../../run-infrastructure/cli/psinode.md#general-options) are enabled, the device will remain unlocked when the server restarts.

| Field    | Type   | Description                 |
|----------|--------|-----------------------------|
| `device` | String | The device id.              |
| `pin`    | String | The user pin for the device |

`POST` to `/native/admin/keys/lock` locks a cryptographic device.

| Field    | Type   | Description    |
|----------|--------|----------------|
| `device` | String | The device id. |

## Server configuration

`/config` provides `GET` and `PUT` access to the server's configuration. Changes made using this API are persistent across server restarts. New versions of psibase may add fields at any time. Clients that wish to set the configuration should `GET` the configuration first and return unknown fields to the server unchanged.

| Field                | Type    | Description                                                                                                                                                                          |
|----------------------|---------|--------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| `p2p`                | Boolean | Controls whether the server accepts incoming P2P connections.                                                                                                                        |
| `peers`              | Array   | A list of peer URLs that the server may connect to. To manage the active connections, see [peer management](../x-peers.md)                                                           |
| `producer`           | String  | The name used to produce blocks. If it is empty or if it is not one of the currently active block producers defined by the chain, the node will not participate in block production. |
| `pkcs11-modules`     | Array   | PKCS #11 modules that provide access to cryptographic devices.                                                                                                                       |
| `hosts`              | Array   | The server's hostnames.                                                                                                                                                              |
| `listen`             | Array   | Interfaces that the server will listen on. Changes to the set of interfaces will take effect the next time the server starts.                                                        |
| `listen[n].protocol` | String  | One of `http`, `https`, or `local`                                                                                                                                                   |
| `listen[n].address`  | String  | (`http` or `https`) An IP address that refers to a local interface                                                                                                                   |
| `listen[n].port`     | Number  | (`http` or `https`) The TCP port number                                                                                                                                              |
| `listen[n].path`     | String  | (`local` only) A path to a local socket                                                                                                                                              |
| `tls`                | Object  | The TLS context. Changes to the TLS context will take effect the next time the server starts.                                                                                        |
| `tls.certificate`    | String  | The path to the server's certificate chain in PEM format                                                                                                                             |
| `tls.key`            | String  | The path to the file containing the private key for the server's certificate in PEM format                                                                                           |
| `tls.trustfiles`     | Array   | A list of files containing trusted root CAs in PEM format.                                                                                                                           |
| `http_timeout`       | Number  | The timeout in microseconds before the server closes idle connections. If it is null or missing, connections do not time out.                                                        |
| `loggers`            | Object  | A description of the [destinations for log records](#logging)                                                                                                                        |

Example:
```json
{
    "p2p": true,
    "peers": ["http://psibase.io/"],
    "producer": "prod",
    "pkcs11-modules": ["libsofthsm2.so"],
    "hosts": ["psibase.localhost"],
    "listen": [
        {
            "protocol": "http",
            "address": "0.0.0.0",
            "port": 8080
        }
    ],
    "tls": {
        "certificate": "psibase.cert",
        "key": "psibase.key",
        "trustfiles": []
    },
    "loggers": {
        "console": {
            "type": "console",
            "filter": "Severity >= info",
            "format": "[{TimeStamp}] [{Severity}]: {Message}"
        },
        "file": {
            "type": "file",
            "filter": "Severity >= info",
            "format": "[{TimeStamp}]: {Message}",
            "filename": "psibase.log",
            "target": "psibase-%Y%m%d-%N.log",
            "rotationTime": "00:00:00Z",
            "rotationSize": 16777216,
            "maxSize": 1073741824
        },
        "syslog": {
            "type": "local",
            "filter": "Severity >= info",
            "format": "{Syslog:glibc}{Message}",
            "path": "/dev/log"
        }
    }
}
```

## Performance monitoring

`/native/admin/perf` reports an assortment of performance related statistics.

| Field          | Type   | Description                                                                                                                                                    |
|----------------|--------|----------------------------------------------------------------------------------------------------------------------------------------------------------------|
| `timestamp`    | Number | The time in microseconds since an unspecified epoch. The epoch shall not change during the lifetime of the server. Restarting the server may change the epoch. |
| `transactions` | Object | Transaction statistics                                                                                                                                         |
| `memory`       | Object | Categorized list of resident memory in bytes                                                                                                                   |
| `tasks`        | Array  | Per-thread statistics                                                                                                                                          |

The `transactions` field holds transaction statistics. It does not include transactions that were only seen in blocks.

| Field         | Type   | Description                                                                                                                      |
|---------------|--------|----------------------------------------------------------------------------------------------------------------------------------|
| `total`       | Number | The total number of transactions received                                                                                        |
| `unprocessed` | Number | The current transaction queue depth                                                                                              |
| `succeeded`   | Number | The number of transactions that succeeded                                                                                        |
| `failed`      | Number | The number of transactions that failed                                                                                           |
| `skipped`     | Number | The number of transactions skipped. This currently means that the node flushed its queue when it was not accepting transactions. |

The `memory` field holds a breakdown of resident memory usage.

| Field          | Type   | Description                                          |
|----------------|--------|------------------------------------------------------|
| `database`     | Number | Memory used by the database cache                    |
| `code`         | Number | Native executable code                               |
| `data`         | Number | Static data                                          |
| `wasmMemory`   | Number | WASM linear memory                                   |
| `wasmCode`     | Number | Memory used to store compiled WASM modules           |
| `unclassified` | Number | Everything that doesn't fall under another category. |

The `tasks` array holds per-thread statistics.

| Field        | Type   | Description                                                            |
|--------------|--------|------------------------------------------------------------------------|
| `id`         | Number | The thread id                                                          |
| `group`      | String | Identifies the thread pool that that thread is part of                 |
| `user`       | Number | The accumulated user time of the thread in microseconds                |
| `system`     | Number | The accumulated system time of the thread in microseconds              |
| `pageFaults` | Number | The number of page faults                                              |
| `read`       | Number | The total number of bytes fetched from the storage layer by the thread |
| `written`    | Number | The total number of bytes sent to the storage layer by the thread      |

Caveats:
The precision of time measurements may be less than representation in microseconds might imply. Statistics that are unavailable may be reported as 0.

```json
{
  "timestamp": "36999617055",
  "memory": {
    "database": "12914688",
    "code": "10002432",
    "wasmMemory": "7143424",
    "wasmCode": "7860224",
    "unclassified": "9269248"
  },
  "tasks": [
    {
      "id": 16367,
      "group": "chain",
      "user": "850000",
      "system": "190000",
      "pageFaults": "1",
      "read": "0",
      "written": "589824"
    },
    {
      "id": 16368,
      "group": "database",
      "user": "6370000",
      "system": "5750000",
      "pageFaults": "0",
      "read": "0",
      "written": "0"
    },
    {
      "id": 16369,
      "group": "http",
      "user": "120000",
      "system": "30000",
      "pageFaults": "0",
      "read": "0",
      "written": "0"
    }
  ],
  "transactions": {
    "unprocessed": "0",
    "total": "6",
    "failed": "2",
    "succeeded": "3",
    "skipped": "1"
  }
}
```

## Logging

- [Console Logger](#console-logger)
- [File Logger](#file-logger)
- [Local Socket Logger](#local-socket-logger)
- [Pipe Logger](#pipe-logger)
- [Websocket Logger](#websocket-logger)

The `loggers` field of `/config` controls the server's logging configuration.

The log configuration is a JSON object which has a field for each logger. The name of the logger is only significant to identify the logger. When the log configuration is changed, if the new configuration has a logger with the same name and type as one in the old configuration, the old logger will be updated to the new configuration without dropping or duplicating any log records.

All loggers must have the following fields:

| Field    | Type             | Description                                                                                                            |
|----------|------------------|------------------------------------------------------------------------------------------------------------------------|
| `type`   | String           | The type of the logger: [`"console"`](#console-logger), [`"file"`](#file-logger), or [`"local"`](#local-socket-logger) |
| `filter` | String           | The [filter](../../run-infrastructure/administration/logging.md#log-filters) for the logger                            |
| `format` | String or Object | Determines the [format](../../run-infrastructure/administration/logging.md#log-formatters) of log messages             |

Additional fields are determined by the logger type.

### Console logger

The console logger writes to the server's `stderr`.  It does not use any additional configuration.  There should not be more than one console logger.

### File logger

The file logger writes to a named file and optionally provides log rotation and deletion.  Multiple file loggers are supported as long as they do not write to the same files.

| Field          | Type    | Description                                                                                                                                                                                                                                                                                                                                                                                                                                              |
|----------------|---------|----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| `filename`     | String  | The name of the log file                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `target`       | String  | The pattern for renaming the current log file when rotating logs. If no target is specified, the log file will simply be closed and a new one opened.                                                                                                                                                                                                                                                                                                    |
| `rotationSize` | Number  | The file size in bytes when logs will be rotated                                                                                                                                                                                                                                                                                                                                                                                                         |
| `rotationTime` | String  | The time when logs are rotated. If it is a duration such as `"P8H"` or `"P1W"`, the log file will be rotated based on the elapsed time since it was opened. If it is a time, such as `"12:00:00Z"` or `"01-01T00:00:00Z"`, logs will be rotated at the the specified time, daily, monthly, or annually. Finally, a repeating time interval of the form `R/2020-01-01T00:00:00Z/P1W` (start and duration) gives precise control of the rotation schedule. |
| `maxSize`      | Number  | The maximum total size of all log files.                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `maxFiles`     | Number  | The maximum number of log files.                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `flush`        | Boolean | If set to true every log record will be written immediately.  Otherwise, log records will be buffered.                                                                                                                                                                                                                                                                                                                                                   |

`filename` and `target` can contain patterns which will be used to generate multiple file names. The pattern should result in a unique name or old log files may be overwritten. The paths are relative to the server's root directory.

| Placeholder                              | Description                                                   |
|------------------------------------------|---------------------------------------------------------------|
| `%N`                                     | A counter that increments every time a new log file is opened |
| `%y`, `%Y`, `%m`, `%d`, `%H`, `%M`, `%S` | `strftime` format for the current time                        |

Both rotation and log deletion trigger when any condition is reached.

When log files are deleted, the oldest logs will be deleted first. All files that match the target pattern are assumed to be log files and are subject to deletion.

Example:
```json
{
    "file-log": {
        "type": "file",
        "filter": "Severity >= info",
        "format": "[{TimeStamp}]: {Message}",
        "filename": "psibase.log",
        "target": "psibase-%Y%m%d-%N.log",
        "rotationTime": "00:00:00Z",
        "rotationSize": 16777216,
        "maxSize": 1073741824
    }
}
```

### Local Socket Logger

The socket type `local` writes to a local datagram socket. Each log record is sent in a single message. With an appropriate format, it can be used to communicate with logging daemons on most unix systems.

| Field  | Type   | Description     |
|--------|--------|-----------------|
| `path` | String | The socket path |

Example:
```json
{
    "syslog": {
        "type": "local",
        "filter": "Severity >= info",
        "format": "{Syslog:glibc}{Message}",
        "path": "/dev/log"
    }
}
```


### Pipe logger

The pipe logger sends log messages to the `stdin` of a subprocess. The format MUST include any necessary framing.

| Field     | Type   | Description                                                                                                |
|-----------|--------|------------------------------------------------------------------------------------------------------------|
| `command` | String | The command will be run as if by `popen(3)` with the working directory set to the server's root directory. |
|           |        |                                                                                                            |

The command SHOULD exit after receiving EOF. If it fails to do so, a configuration change that updates the command may terminate the previous command with a signal.

Examples:
```json
{
    "syslog": {
        "type": "pipe",
        "filter": "Severity >= info",
        "format": "{FrameDec:{Syslog:rfc5424}{Message}}",
        "command": "nc --send-only --ssl-verify --ssl-cert logcert.pem --ssl-key logkey.pem logs.psibase.io 6154"
    },
    "alert": {
        "type": "pipe",
        "filter": "Severity >= error",
        "format": "notify-send -a {Process} -i /usr/share/psibase/icons/psibase.svg '{Process} {Channel}' \"{Escape:$`\\\":{Message}}\"\n",
        "command": "/bin/sh"
    }
}
```

### Websocket logger

`/native/admin/log` is a websocket endpoint that provides access to server logs as they are generated. Each message from the server contains one log record. Messages sent to the server should be JSON objects representing the desired logger configuration for the connection.

| Field  | Type   | Description                                                                                                                                                                  |
|--------|--------|------------------------------------------------------------------------------------------------------------------------------------------------------------------------------|
| filter | String | The [filter](../../run-infrastructure/administration/logging.md#log-filters) for this websocket. If no filter is provided, the default is to send all possible log messages. |
| format | String | The [format](../../run-infrastructure/administration/logging.md#log-formatters) for log messages. If no format is provided, the default is JSON.                             |

The server begins sending log messages after it receives the first logger configuration from the client. The client can change the configuration at any time.  The configuration change is asynchronous, so the server will continue to send messages using the old configuration for a short period after client sends the update but before the server processes it.
