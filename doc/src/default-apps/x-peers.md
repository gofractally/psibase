# x-peers

The `x-peers` service manages connections to other nodes.

## HTTP Endpoints

| Method | URL              | Description                                                      |
|--------|------------------|------------------------------------------------------------------|
| `POST` | `/graphql`       | Handles GraphQL queries                                          |
| `POST` | `/connect`       | Connects to another node                                         |
| `POST` | `/disconnect`    | Disconnects an existing peer connection                          |
| `POST` | `/users`         | Changes whether a user account is allowed to peer with this node |
| `POST` | `/authorization` | Sets a token to be passed with peering requests                  |
| `GET`  | `/p2p`           | WebSocket endpoint that accepts connections from other nodes     |


### GraphQL

```graphql
type Query {
    """
    A list of all peers that the node is currently connected to. The
    primary key is the connection ID. Takes the usual connection
    arguments.
    """
    peers(...): Connection<Peer>
}

type Peer {
    """
    The peer id. The id is unique, but may be reused after a
    connection is closed. Can be passed to /disconnect
    """
    id: Int!
    """
    The IP address/port of the peer. This may be empty if the
    connection has not yet been established.
    """
    endpoint: String!
    """
    All the URLs that have been used to connect to the peer.
    May come from other connections.
    """
    urls: [String!]!
    "The hostname used to connect or the hostnames reported by
    the peer"
    hosts: [String!]!
}
```

### connect

`/connect` creates a new p2p connection to another node. To set up a peer that will automatically connect whenever the server is running, use the [`peers` config field](x-admin/http-endpoints.md#server-configuration).

| Field | Type   | Description                                    |
|-------|--------|------------------------------------------------|
| `url` | String | The remote server, e.g. `"http://psibase.io/"` |

### disconnect

`/disconnect` closes an existing p2p connection. Note that if the connection was configured to connect automatically on either this node or the peer, it will try to reconnect immediately.

| Field | Type   | Description                       |
|-------|--------|-----------------------------------|
| `id`  | Number | The id of the connection to close |

### users

`/users` adds or removes a user from the list of accounts that are allowed to peer with this node. An account on the list that its owner froze (`accounts::ownerFreeze`) is not let in by it: the freeze is read each time a connection is made, so a token from before the freeze opens no new connection, and a connection that is open goes on.

| Field     | Type    | Description                                 |
|-----------|---------|---------------------------------------------|
| `account` | String  | An on-chain account                         |
| `accept`  | Boolean | Whether peering requests should be accepted |

### authorization

`/authorization` sets a token to be passed with outgoing peering requests to a specific peer.

| Field   | Type           | Description                                              |
|---------|----------------|----------------------------------------------------------|
| `url`   | String         | The peer that the token should be used for               |
| `token` | String or null | A bearer token to be passed in an `Authorization` header |

The token is a sign-in at THE PEER, as an account the peer accepts (its `/users`), made there
(`POST /login` on its `transact`, `psibase login`). This node keeps it as it was given and sends
it each time it connects to that URL. It cannot make another: it holds no key of that account.

The peer looks at the token once, when the connection is made. A connection that is open goes
on when the token ends. The next attempt to connect is then refused (`401`, unless the peer
accepts every connection: `p2p` on), and so is every one after it: for a peer it is set to stay
connected to, this node tries again at its usual intervals, each time with the same token. A
token ends after 30 days, when it is given up, and when the authority of its account changes
(see [What ends a sign-in](transact.md#what-ends-a-sign-in)). So after a key of the peer account
is replaced, a connection to that peer that was lost does not come back until somebody signs in
there again and posts the new token here.

### p2p

`/p2p` accepts incoming p2p connections. This requires the [`p2p` config option](x-admin.md#accept-incoming-p2p-connections) to be enabled or for the request to be from a whitelisted account that its owner has not frozen.
