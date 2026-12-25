# x-admin

The adminstrator service provides tools for monitoring and controlling the server.

## Authentication

Access to `x-admin` is allowed only if
- The request carries the session of the node's admin (signed in at the admin page with the admin's passkey, or with the admin's secret key on a node whose admin is one), or the short-lived token that page is given for the node's other local services, or
- The user is logged in as a chain account that an admin has appointed.

The first passkey is enrolled at the admin page with a one-time password taken from the environment variable `PSIBASE_ADMIN_ENROLL_PASSWORD` when the node starts. Signing in with the passkey also unlocks the node's vault.

No network address makes a request an admin's (the loopback interface included), and no password is taken with a request. The one exception is a test node, started with `--insecure-test-mode` (this machine only): requests over its UNIX socket are an admin's.

### An admin without a passkey

The passkey is the first way and stays so. Under "Other options" on the same page, the node's admin can be a secret key instead: 32 random bytes, written as a WIF key. The page makes one and shows it once, to be kept in a password manager, or takes one the person brings. Use a key that was made at random: a key made from a phrase can be guessed by someone who copies the node's disk.

- It is set up behind the same one-time password as a passkey. Five wrong passwords in all close both ways of setting the admin up until the node starts again.
- The key is typed or pasted at every sign-in, and again at every change to the node's vault, where a passkey would be touched. The page keeps nothing of it once it is used: not in storage, in the address or in a log.
- The key never leaves the page. Two things are made from it there, each under its own label: the secret that unlocks the node's vault, exactly as a passkey's answer gives one, and a key that signs the admin in. The node keeps only the public half of that sign-in key, which opens nothing in the vault, and tells it to nobody.
- A node has one admin: a passkey or a secret key. The page shows the sign-in that fits, and the node refuses the other in words.
- Whoever has the key is the node's admin. The node keeps no copy of it and cannot give a lost key back; without it, what the node's vault holds cannot be opened.

What is made from the key and how a sign-in is proved is in `rust/node/psinode/VAULT.md`, section 2.

### Local test nodes

To sign in to a test node from a browser without a passkey prompt, set its admin up as a secret key, as on any other node: start it with `PSIBASE_ADMIN_ENROLL_PASSWORD` set, open its `x-admin` page, choose "Other options" and give the one-time password. A test node has no password of its own.

A test node's vault is already open, by the node's test option and not by the key. The key is recorded there as an admin that waits, as a passkey enrolled on a test node is, and unlocks nothing. A test node's vault asks for no touch, so the admin who signed in administers the node and changes what its vault holds from the admin page, without being asked for the key again; the page shows "Development vault" for as long as that is so. On a node that is not a test node every change to the vault asks for the key.

## Configuration Options

All of these options can also be specified on the command line or in the server's config file. Changes applied through the web API will be saved to the config file and will be remembered across server restarts. Except where noted otherwise, a new configuration takes effect when saved.

### Block Producer Name

The name that the server uses to produce blocks. It must be a valid [account name](../development/services/cpp-service/reference/magic-numbers.md#psibaseaccountnumber). The node will only produce blocks when its producer name is one of the currently active producers specified by the chain. To disable block production, the producer name can be left blank.

### Host

The root host name for services. If it is empty, the HTTP API will not be usable.

### Port

The TCP port on which the server listens. The server must be restarted for a change to the port to take effect.

### Logger

See [Logging](x-admin/http-endpoints.md#logging) for a list of the available logger types and their parameters.

### Incoming connection policy

The `p2p` config option (`--p2p`). Also editable on the Peers page under Settings. Chooses who may open a P2P connection to this node:

- **Accept all incoming P2P connections** — any peer may connect (`p2p` enabled).
- **Accept incoming P2P connections from whitelisted accounts only** — only accounts listed under [Allowed peers](#allowed-peers) may connect (`p2p` disabled). With an empty allow list, no incoming P2P connections are accepted.

## Peering

Peer connections and the incoming allow list are managed on the Peers page (and via [x-peers](x-peers.md)).

### Allowed peers

A whitelist of on-chain accounts that may open an incoming P2P connection when [Incoming connection policy](#incoming-connection-policy) is set to accept whitelisted accounts only. The list is unused while the policy accepts all incoming connections. It is stored by [x-peers](x-peers.md) and is not part of the server config file.
