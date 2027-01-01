# x-admin

The adminstrator service provides tools for monitoring and controlling the server.

## Authentication

Access to `x-admin` is allowed only if
- The request carries the session of the node's admin passkey (signed in at the admin page), or the short-lived token that page is given for the node's other local services, or
- The user is logged in as a chain account that an admin has appointed and that its owner has not frozen (`accounts::ownerFreeze`). The freeze is read at each request: from the freeze on the account is no admin, with a sign-in from before it as with a new one, and the short-lived token the admin page was given for the account ends with the freeze. What the account did as an admin before stays: an account it appointed, a setting it changed, code it set for a local service (`PUT /services/*`, that of `x-admin` included), a key it had the node make or import (`POST /native/admin/keys`). A stream of the node's log, of its state changes or of its database health that it opened goes on until the connection closes (`/native/admin/log`, `/native/admin/rs/state-delta-stream`, `/native/admin/health/stream`): the admin check is made once, when the connection is opened. One token stays too: the one `POST /admin_login` gives an admin's request that has no passkey session. It names `x-admin` and no account and lasts 30 days; nothing at the node ends it sooner, and only its holder gives it up (`POST /logout`). Where the account took one before the freeze, it still reads `transact`'s `/stats` and the events service's `/sql`. It changes no setting as long as `x-admin` is not itself on the list of admins: the list takes any name, and with `x-admin` on it the token passes the admin check as that account.

The first passkey is enrolled at the admin page with a one-time password taken from the environment variable `PSIBASE_ADMIN_ENROLL_PASSWORD` when the node starts. Signing in with the passkey also unlocks the node's vault.

No network address makes a request an admin's (the loopback interface included).

### Local test nodes

A node started with `--insecure-test-mode` accepts admin requests over its UNIX socket. To sign in from a browser without WebAuthn, set `PSIBASE_DEV_ADMIN_PASSWORD` (16–256 bytes) before starting the test node. Use a unique development password, leave `PSIBASE_ADMIN_ENROLL_PASSWORD` unset, and open the node's `x-admin` page. An existing passkey takes precedence.

The password starts a browser session only. It does not encrypt or unlock the test vault, which is already open. Five consecutive wrong passwords disable password login until restart. Restarting the node ends all development password sessions. Nodes outside test mode ignore this variable.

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

A whitelist of on-chain accounts that may open an incoming P2P connection when [Incoming connection policy](#incoming-connection-policy) is set to accept whitelisted accounts only. The list is unused while the policy accepts all incoming connections. An account on it that its owner froze (`accounts::ownerFreeze`) is not let in by it. It is stored by [x-peers](x-peers.md) and is not part of the server config file.
