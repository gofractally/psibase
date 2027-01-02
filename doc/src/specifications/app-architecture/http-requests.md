# HTTP requests

```mermaid
flowchart TD
   200[200 OK]
   404[404 Not Found]
   307[307 Temporary Redirect, not cached]
   303[303 See Other, not cached]

   A[HTTP Request]
   B[psinode]
   X[x-http service]
   C[http-server service]
   sites[sites service's serveSys action]
   serveSys{{serveSys handles request?}}

   A --> B --> X --> C
   sites --> E{{was site data found?}} -->|yes| 200
   E -->|no| 404
   C --> R{{root host / no subdomain?}}
   R -->|yes| homeRedir["redirect to the front page (the dock, home)"] --> 307
   R -->|no| SR{{subdomain has HttpServer redirect?}}
   SR -->|yes| sibRedir[redirect to sibling subdomain] --> 307
   SR -->|no| G{{target begins with '/common/'?}}
   G -->|yes| common['common-api' service's serveSys action] --> serveSys
   G -->|no| OA{{a browser tab's document, where the dock declared a page at its own address and the app did not?}}
   OA -->|yes| dockRedir["redirect to the same place in the dock (home)"] --> 303
   OA -->|no| J{{Has registered server?}}
   J -->|yes| L[registered server's serveSys action] --> serveSys
   J -->|no| sites
   serveSys -->|yes| 200
   serveSys -->|no| sites
```

## Query Service

Each subdomain can have a query service which provides a `serveSys` action. The services run in RPC mode; this prevents them from writing to the database, but allows them to read data they normally can't.

## Sites

[SystemService::Sites] provides web hosting for static content. It allows uploading files and managing a limited set of headers. In addition, a subdomain can be configured for a single page application or can mirror content from another subdomain.

## Redirects

The root host (no subdomain) redirects to the network's front page: the dock, at the `home` subdomain, unless the network chose another app with [SystemService::HttpServer::setFrontPage]. (The base system has no other front page.) If a subdomain owner configured [SystemService::HttpServer::setRedirect], all requests to that subdomain, `/common/` paths included, are redirected to the destination subdomain (path and query preserved). Both redirects are temporary (307) and sent with `Cache-Control: no-store`: either can be changed, and the next request sees the change.

## Own-address redirect

An app's page is shown inside the dock: the app `home`, which shows each app's page in a frame and whose address for a place in an app is `/@<app>/<path>`. So a person who opens an app's own address in a browser tab (a typed address, a bookmark, a link from another site) is sent to the same place in the dock: a request for `<app>.<root>/<path>` is answered with a redirect to `home.<root>/@<app>/<path>`, with the path and the query as they came. The redirect is `303 See Other`, sent with `Cache-Control: no-store`. It always leads to `home`: the front page the network chose for its bare name ([SystemService::HttpServer::setFrontPage]) does not move it.

Nobody is sent on until the dock has said that it is there. The rule applies on a network where `home` itself declared a page at its own address (below), which the package Home does in its install step. On a network where `home` has not declared, every app's address is served to a tab as before.

What is redirected is exactly this: a `GET` whose `Sec-Fetch-Dest` header is `document`, which is what a browser sends for the page at the top of a tab. Every other request is served at the app's own address as before: the document of a frame (`Sec-Fetch-Dest: iframe`, which is how the dock loads the app's page), a script's `fetch`, a picture, a `POST`, a `HEAD`, and any client that sends no `Sec-Fetch-Dest` header at all, such as a command-line client or a fetcher that reads a link's page to show a preview of it.

Never redirected:

- the dock's own host (`home`), so a tab that was sent there stays there;
- the supervisor's host and the vault's host, whose pages are shown at the top of a tab;
- a host whose label begins with `x-`: a node's own services, `x-admin` for one;
- a target under `/common/`: the platform's routes on every host, among them the entering page of a sign-in (`/common/enter`), which is a tab's document on the app's own host;
- a target under `/proxy/`, which stays refused to a tab;
- an app that declared that it offers a page at its own address;
- the front page app, where the network chose one other than `home`: its own host is served as before;
- a request that cannot be sent on cleanly, which is served as before and not refused: one whose target is not a plain local path (it begins with one `/` and not with two, holds no backslash and no control character, and is at most 2048 characters long), and one whose `Host` header names a port that is not a number.

An app declares by sending [SystemService::HttpServer::setOwnAddress] with `true` from its own account, and takes the declaration back with `false`. [SystemService::HttpServer::hasOwnAddress] reads it. A package says it in its install step (`postinstall.json`), as the documentation site does:

```json
[
    {
        "sender": "docs",
        "service": "http",
        "method": "setOwnAddress",
        "data": { "ownAddress": true }
    }
]
```

The apps of the base system that declare: `home` (the dock, of itself), `docs`, `accounts` (its approval page stays at the top of a tab), `appstore`, `bridge`, `relay`, and `ipfs`. The address of a file (`ipfs.<root>/@<account>/<folder>/<name>`) is one of the addresses of the Files page: a tab that opens it is shown the file or starts its download, and where the path names a folder or nothing it gets the Files page, which shows the folder or says that nothing has that name. A visitor with no session is answered the same wherever the Files app answers visitors. The Files page is therefore served at its own address and runs there. An app that declared can still have a page that is used in the dock alone: such a page calls `onlyInHome` of the shared library (`@psibase/common-lib`) before anything else, and at the top of a tab it hands the tab to the dock. The Accounts page does.

The declaration is a row of its own. It is not [SystemService::HttpServer::setPublic], which says that an app answers whoever comes and pays for it: a public app that did not declare is still sent into the dock.

The rule stands after the refusal of a frozen account, after a subdomain's own redirect (`setRedirect`) and after the refusals under `/proxy/`, and before the sign-in check. On a node where visitors must sign in, a signed-out tab at an app's own address is therefore sent into the dock first. The last step of a sign-in on an app's host loads the page the visitor came for on that host, and that load is redirected into the dock once.

What else holds:

- The redirect's host is `home`'s subdomain of the request's own root host, and nothing else. What comes from the request is its target, and the port of its `Host` header, which is a number. Every redirect this service sends to another subdomain (the root host's, a subdomain's own, the way to the sign-in page) has the `Host` header's port only where it is a number, and leaves any other text after the host's last colon out.
- The rule reads no site policy and refuses nothing: a request it does not redirect is served as it is without the rule.
- An address whose label names no account is redirected like any other, and the dock says that there is no such app. (A long name that is nobody's account is taken for the bare root host, as before, and goes to the front page.)
- Every answer to a `GET` that this service sends from the rule's place on carries `Vary: Sec-Fetch-Dest`: the `200` too, at every host but `home`, the supervisor's, the vault's and those whose label begins with `x-`, whether the app declared or not and whether the dock did or not. Without it a browser could show a document it kept for the dock's frame at the top of a tab, with no request. Not given the header: a `HEAD`; an answer made before the rule's place (a refusal between hosts, a redirect of the root host or of a subdomain's own, a refusal under `/proxy/`); a target under `/common/` or `/proxy/`; and an answer that a service sends by itself instead of returning it (`sendReply`, at once or after it put the answer off).
- The header costs no read. The rows of the rule (the dock's declaration, the app's, the front page) are read only for a `GET` of a tab's document.
- The dock can draw an app's page only where the page's own policy lets the dock's host frame it (`frame-ancestors`). The policy a site has by default does: it names the site's own host and the dock's (`frame-ancestors 'self' home.{{root}}`). An app, or an account's site, whose own policy shuts the dock out declares a page at its own address. One that wrote a policy of its own that does not let the dock frame it, and did not declare, is not drawn in the dock at its first open: after a short wait the dock says that the app cannot open inside this page, with a press that loads the frame anew.
- A host that a node's operator put behind `x-proxy` is answered by the server behind the proxy and does not reach this service: such an app is not redirected.

**The redirect is for people. It is no safety boundary.** A client that leaves `Sec-Fetch-Dest` out, or sends another value, is given the app's page at its own address, and the page runs there. What a page at an app's own address cannot do is send a transaction, and that is held by another rule, which the http service applies to every request wherever its page was loaded: [browser transaction submission](client-plugins/browser-status.md#browser-transaction-submission).

## Common

The [common-api service](../../default-apps/common-api.md) handles endpoints which start with the `/common*` path across all domains. It handles RPC requests and serves files.

## XHttp

The local [x-http](../../default-apps/x-http.md) service handles dispatching of local service subdomains. Node operators can also configure it to intercept any request. Requests which start with `/native`, e.g. `/native/admin/status` have special processing in `psinode` and are not allowed on most subdomains.

## CORS

psinode accepts CORS preflight requests by default, because almost all queries are read-only—user services are not even allowed to write mutable state in queries. This can be overridden by explicitly handling `OPTIONS` requests in the few system services that need it (`push_transaction` being the most notable). CORS headers can be set by services and most of the convenience functions include them.

## Authentication

When a user logs in to an app, the client-side infrastructure signs a login request and sends it to the [login endpoint](../../default-apps/transact.md#login) to get a JWT. This token is set as a cookie on the app's domain and also sent in an `Authorization` for any HTTP requests made by plugins. HttpServer extracts the username from the token and passes it to query services.
