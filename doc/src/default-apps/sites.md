# sites

The `sites` service is used to host content for an account and serve it over HTTP to the account's subdomain.

# Service docs

{{#cpp-doc ::SystemService::Sites}}

# Additional design notes

## Default account page

Every subdomain for valid account names is reachable, even for accounts that never upload any content or don't exist. One exception: a long name whose number is a hash is served only under the spelling its account was registered with; any other label with that number goes to the network's front page. When a browser requests a page that matches none of an account's content, and the account has no `/index.html` and no proxy, the `sites` service serves a default page with a `404 Not Found` status. The page tells visitors there's nothing at that address yet, and links the account's owner to the Workshop app (when installed) and to the developer docs.

The default page is uploaded by the `common-api` service at `/common/default-pages/index.html`, along with the stylesheet and script it loads from the same directory. Since every `/common/` path is served by `common-api` on every subdomain, these files are always available and can't conflict with an account's own files.

The account's own content always takes precedence. Other requests that match nothing, such as subresource loads (e.g. `/style.css` or a plugin's `.wasm`), `fetch()` calls, and CLI tools, get a plain `404 Not Found`, because their `Accept` header doesn't prefer HTML. An account that has an `/index.html` or a proxy never gets the default page; its misses are looked up in its proxy's content, if it has one, and otherwise get a plain `404 Not Found`. Sites in SPA mode are the exception: they serve their own `/index.html` for every path without a file extension, so they can render their own not-found view.

## CSP header baseline

The `Content-Security-Policy` header aids security efforts, as modern browsers restrict the capabilities of the document on the client-side according to the policy expressed in this header. The sites server uses a strict baseline CSP header; apps with additional requirements (e.g. the supervisor, prompt pages, or sites built with tooling that emits inline scripts) override it with the `setCsp` action.

Host sources are written scheme-relative (no `http://`/`https://` prefix), so the same policy works over `http` in local development and `https` in production. The `{{root}}` keyword (see below) is replaced at serve time with the root domain of the request.

| Default policy    | Values                                                       |
| ----------------- | ------------------------------------------------------------ |
| `default-src`     | `'self'`                                                     |
| `script-src`      | `'self'`                                                     |
| `style-src`       | `'self' 'unsafe-inline'`                                     |
| `img-src`         | `'self' data: profiles.{{root}}/avatar/ branding.{{root}}` |
| `font-src`        | `'self'`                                                     |
| `connect-src`     | `'self' profiles.{{root}} tokens.{{root}}`                   |
| `frame-src`       | `supervisor.{{root}}`                                        |
| `frame-ancestors` | `'self' home.{{root}}`                                       |
| `base-uri`        | `'none'`                                                     |
| `form-action`     | `'self'`                                                     |
| `object-src`      | `'none'`                                                     |

Notable consequences of the strict baseline:

- Inline `<script>` tags, `eval`, and CDN-hosted scripts are blocked.
- Pages may only be embedded by their own origin and by the dock (`frame-ancestors 'self' home.{{root}}`): the dock, `home`, shows an app's page in a frame, and a browser tab that opens an app's own address is sent there (see [HTTP requests](../specifications/app-architecture/http-requests.md#own-address-redirect)). Every site with no policy of its own can therefore be framed by the dock, the site of `perms` among them (its `app.toml` states no `frame-ancestors` of its own). The permission prompt of `perms` keeps a policy of its own for that one page (`_csp-paths`), which lets the supervisor alone frame it. Pages designed to be embedded by the supervisor (e.g. plugin prompt pages) need to widen `frame-ancestors` to include the supervisor's origin.
- The supervisor is the only origin a page may embed. This covers the hidden supervisor iframe used by apps that make plugin calls; apps that don't (e.g. static sites) simply never mount a frame.
- `fetch` and WebSocket connections are limited to the app's own origin plus the `profiles` and `tokens` services. `'self'` covers an app's own `/graphql` and RPC endpoints and the `/common/*` endpoints (served same-origin on every subdomain). `profiles.{{root}}` and `tokens.{{root}}` are granted because shared UI pieces (profiles, token icons) fetch them from nearly every app; both expose only public data, and writes require signed transactions.
- Cross-subdomain image loads are limited to user avatars (served by the `profiles` service at `profiles.{{root}}/avatar/<account>`) and the network logo (served from `branding.{{root}}`). A token's icon is not a cross-subdomain load: a page asks for it through its own host, at `/proxy/ipfs/ipfs/<content id>`, which `'self'` covers.

### Dynamic CSP

If the baseline CSP is insufficient, the `sites` service allows users to customize the header for their entire site or for a specific path using the `setCsp` action.

The priority of the CSP header applied to content is given to a header set for a specific path, then the header set for an entire site, and finally will default to the default policy if no custom headers were provided.

Note that a custom CSP **completely replaces** the baseline for the content it covers — the policies are not merged — so a custom CSP should be a complete policy.

#### The `{{root}}` keyword

User-defined CSP strings may include the keyword `{{root}}`. Any `{{root}}` in the CSP is replaced with the root domain of the request, including the port when present (e.g. `psibase.localhost:8080` in local development, or `example.com` in production).

Host sources that use `{{root}}` are typically written scheme-relative (no `http://`/`https://` prefix) so the same policy works over both local HTTP and production HTTPS. For example:

```
default-src 'self'; connect-src 'self' {{root}} *.{{root}}; frame-src supervisor.{{root}};
```

becomes, on a local node:

```
default-src 'self'; connect-src 'self' psibase.localhost:8080 *.psibase.localhost:8080; frame-src supervisor.psibase.localhost:8080;
```

This lets apps loosen or tighten CSP for sibling subdomains without hardcoding a specific root domain (and without falling back to `*`, which would discard subdomain-specific clamping).

## HTTP caching

On upload, the `sites` server calculates and stores a hash of the content at each path. The server now returns the hash in an [`etag`](https://developer.mozilla.org/en-US/docs/Web/HTTP/Headers/ETag) header, as well as setting the `cache-control` header to `no-cache`.

This cache policy tells the browser to add, on any subsequent requests for the same content, an `If-None-Match` header with the previously sent ETag value. The server then has a chance to respond with `304 Unmodified`, allowing the browser to use its cached value for the asset, rather than initiating a fresh transfer.

This helps reduce the load on the server and speeds up subsequent page loads.

## Compression

Uploading assets to a psibase network using the the psibase CLI will automatically apply [Brotli](https://en.wikipedia.org/wiki/Brotli) compression to content of a supported mime type.

Automatically compressed types:

- text/plain
- text/html
- text/css
- application/javascript
- application/json
- application/xml
- application/rss+xml
- application/atom+xml
- image/svg+xml
- font/ttf
- font/otf
- application/wasm

Compression level can be specified in every CLI where it makes sense:

- `psibase boot -z <LEVEL>`
- `psibase upload -z <LEVEL>`
- `psibase install -z <LEVEL>`
- `cargo psibase install -z <LEVEL>`

The compression level ranges from 1-11, where 1 is the fastest and 11 is the best compression. The default value is 4.

### Fallback decompression

If the client uses the `Accept-Encoding` HTTP request header to indicate that it does not support the encoding type of the requested content, and the server knows how to decompress the content, then the server will automatically decompress the content before serving it to the client.

The only encoding type that currently supports fallback decompression is Brotli.
