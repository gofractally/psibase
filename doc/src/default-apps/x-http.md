# x-http

The `x-http` service manages all incoming and outgoing HTTP requests and some special sockets. This service is for node operators and local services. Regular services should interact with [http-server](http-server.md) instead of calling `x-http` directly.

## HTTP Endpoints

| Method | URL                | Description                                                 |
|--------|--------------------|-------------------------------------------------------------|
| `POST` | `/register_server` | Registers a service to handle HTTP requests for a subdomain |

### register_server

Registers a service to handle HTTP requests for a subdomain

Requests sent to the subdomain will be forwarded to the `serveSys` action of the subdomain's registered `server`. If no server is registered or if the server does not handle the request, the  request will be handled by `http-server`, unless the subdomain is for a local service, in which case it will be handled by `x-sites`.

`http-server` also allows registration of servers. Registration in `http-server` is network-wide and is controlled by the account owner. Registration in `x-http` is local to a single node and is controlled by the node operator. A server registered in `x-http` will be tried before the one registered in `http-server`.

| Field     | Type   | Description                            |
|-----------|--------|----------------------------------------|
| `service` | String | The subdomain                          |
| `server`  | String | The service that handles HTTP requests |

Example:
```json
{
    "service": "x-peers",
    "server": "x-peers"
}
```

## A sign-in token that was passed over

A request may carry a sign-in token that is no session: one that has ended, or one that another
node's key signed. The token is passed over and the request is answered as one that came without
it. `x-http` says so on that answer with one response header:

```
WWW-Authenticate: Bearer error="invalid_token"
```

`x-http` asks the transaction service once, when the request comes (`r-transact`:
`lookupSession`), keeps what it said with the request's socket, and adds the header last, where
the reply is sent (`sendReply`, `accept`, the reply of a node-local service, its own redirect
and `404`). The fact goes with the request while its reply is kept back.

- A service cannot set the header and is not shown that it will be added.
- A `Bearer` challenge with an `error` parameter that a reply already carries is taken off first,
  whoever wrote it: a node-local service, or a server behind `x-proxy`. The challenge alone:
  what else the header's value holds stays, and a header that held nothing else is not sent.
  The value is read member by member (commas outside quoted strings part the members): only the
  first word of a member names a scheme, and a parameter's value names nothing.
- Any other challenge stays. A client is sent one `WWW-Authenticate` header, so where the reply
  carries one the sign joins its value, as one more challenge of the list:
  `Basic realm="up", Bearer error="invalid_token"`. Of several `WWW-Authenticate` headers it
  joins the last; the earlier ones do not reach a client, as before there was a sign.
- The header is on no answer a cache may keep: not on a `304`, not with `ETag`, `Last-Modified`
  or `Expires`, not with `CDN-Cache-Control` or `Surrogate-Control` (a store between may keep
  an answer by those), not where `Cache-Control` lacks `no-store` (of several `Cache-Control`
  headers the last decides: it is the one a client is sent). Where an answer has no
  `Cache-Control`, the header comes with `Cache-Control: no-store`.
- Where the header is added, its name is added to `Access-Control-Expose-Headers`: to the last
  list the reply names, which is the one a client is sent, or as a list of its own.

What counts as a token that was passed over, and what does not, is in
[transact](transact.md#how-the-holder-of-a-token-is-told-that-it-was-passed-over).

## Actions

{{#cpp-doc ::LocalService::XHttp}}
