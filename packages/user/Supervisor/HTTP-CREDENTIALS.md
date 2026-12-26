# Vault-backed HTTP for client plugins

Use `psibase_client_plugin::host::http_credential` for a browser request that needs an API key or explicit permission to contact a local model. The argument and result are JSON strings. The call must originate in a signed-in personal page. A subscription update, timer, role, terminal or read-only invocation cannot use it. The normal `outside` API still uses its existing limits and carries no credential.

## Who is trusted

1. Home forwards a call from an installed page. The broker supplies the initiating app and the plugin that calls the host. Supervisor supplies the current network and user. The call cannot specify these identities.
2. The owning app's settings page asks its plugin to set up a named connection. Home checks the originating Supervisor frame, selected app and account. It opens a Vault-origin document with a one-time ticket. Only Vault collects the key. The user can shorten the requested lifetime or reduce the allowed call count.
3. Vault encrypts the grant and credential on this device under a separate purpose for that user and app. The app receives a public connection version. Replacing the connection changes the version. Cancellation of a replacement leaves the old grant intact.
4. For each request, Supervisor checks the stored policy, version, requesting plugin, initiating app, method, route, headers and body. Vault checks the version, expiry, delegation and available calls again. A Web Lock covers the read, debit and write across tabs. The debit happens before network I/O, so a failed request can still consume a call.
5. Vault releases the credential to the trusted Supervisor frame for this request. A private port connects it to a short-lived, same-origin network frame. That frame rechecks the policy, adds the header and fetches the resource. The response visible to plugins includes only status, selected headers and a UTF-8 body. The credential never crosses the page or plugin API, appears in a request URL, or enters the shared worker.

An approved provider receives the credential and request data. Choose a provider you trust. Matching a method and path cannot constrain an endpoint's interpretation of JSON or query parameters. A malicious endpoint can echo or transform secrets. Literal reflection is rejected as a precaution. The browser, Vault, Supervisor, Home and the code delivered to those trusted origins are part of the trust boundary. A person controlling the browser can inspect its network traffic.

## Set up a connection

Use a fresh 16-byte random ticket in lowercase hexadecimal. Name each connection with 1–64 lowercase ASCII letters, digits, underscores, periods or hyphens, starting with a letter or digit. Construct the policy in the plugin. Never take a destination from a model response, project or URL parameter.

```json
{
  "action": "setup",
  "name": "translation",
  "ticket": "130106958ac64acf97cbbeafdf26e562",
  "policy": {
    "label": "Translate selected text",
    "origin": "https://api.example.org",
    "auth": "bearer",
    "delegated": false,
    "routes": [{ "method": "POST", "path": "/v1/translate" }],
    "maxCalls": 20
  }
}
```

The optional `expires` is an absolute Unix timestamp in milliseconds. The optional `maxCalls` is an integer from 1 through 1,000,000. The dialog can impose tighter limits. A policy specifies one canonical HTTPS origin without a trailing slash. Plain HTTP is accepted only for keyless requests to localhost or 127.0.0.1 with an explicit port. Authentication values are `bearer`, `x-api-key` and `none`.

Use up to 32 literal path rules for GET, POST, PUT, PATCH or DELETE. By default each rule is exact. A rule with `"prefix":true` also accepts descendants at a slash boundary. Query strings are excluded from path matching. Fragments, traversal, ambiguous encodings and redirects are refused. Validate query parameters and operation semantics inside the plugin.

To upgrade a saved AI connection that allows inference only, the AI owner can send `"reuse":true` on a new setup request with the same name, origin, authentication, delegation and exact POST routes. Append a single exact GET route for `/v1/models` or, for Gemini, `/v1beta/openai/models`. Omit request limits and expiration from the proposal. Vault displays a separate approval, preserves the original expiration and remaining calls, and returns a new version on acceptance. Declining leaves the old connection intact. Each page of model results uses one HTTP request. Supervisor adds Anthropic browser headers only for explicitly approved Messages and Models requests.

Only the owner can set up or forget a connection or check a setup ticket. With `delegated:true` the owning plugin may also use that connection when another app calls it. This does not transfer the credential to that app. The owning plugin is responsible for caller validation, consent, purpose and data minimization. The [AI plugin](../Ai/client-plugin/src/lib.rs) implements per-app approvals, cancellation and revocation. The [GitHub plugin](../Github/client-plugin/src/lib.rs) binds each grant to an initiating app, a repository, a read or push scope and a Vault connection version. Its [operation decoder](../Github/client-plugin/src/operation.rs) constructs the URL and body from a closed set of Git operations.

## Status and requests

Poll `{"action":"status","name":"translation","ticket":"…"}` until the setup result is no longer pending. Tickets expire after five minutes. Omit the ticket to inspect the active grant. Each reply has `ready`, `pending` and `state`. Possible states are `ready`, `pending`, `declined`, `missing`, `expired` and `exhausted`. A saved connection can also return its policy, version and remaining count. Only use a ready connection. Bind each request to the version the caller selected.

```rust
let reply = psibase_client_plugin::host::http_credential(
    serde_json::json!({
        "action": "request", "name": "translation", "version": version,
        "job": job, "method": "POST", "path": "/v1/translate",
        "body": serde_json::json!({"text": text}).to_string()
    }).to_string()
).await?;
```

The optional job ID uses the name grammar. The response has `status`, `headers` and `body`. A non-success status is an HTTP reply. Policy and transport failures are host errors. Do not forward raw provider errors to other apps. Only Accept, Content-Type, X-GitHub-Api-Version and Anthropic-Version request headers are accepted. Supervisor sets JSON by default for non-GET requests. The transport omits cookies and referrers, refuses redirects, requires browser CORS access and limits requests and replies to 12 MiB each with a ten-minute timeout. Apps can set smaller limits.

Use `{"action":"cancel","name":"translation","job":"…"}` to stop a pending request in the same Supervisor frame. An owner can cancel delegated work. Use `{"action":"forget","name":"translation"}` to delete a grant and cancel work in that frame. Already-sent requests can still be executed or billed. Forgetting a connection does not revoke the credential at the provider.

## Repository connections

The GitHub client can keep a connection for a specific repository or request one account connection named `github-account`. The latter covers the repositories accessible to the user's fine-grained token. In Vault the user chooses how long to keep the connection and can limit the request count. A connection's permissions are a ceiling. Sharing access with another app still requires the GitHub plugin's own permission checks.

Supervisor binds the account profile to the `github` plugin, a bearer token at `https://api.github.com`, repository discovery at `GET /user/repos`, and Git data operations under `/repos/:owner/:repo`. The two placeholders are recognized only in this fixed route set. They cannot be used to introduce wildcard routes for other apps or destinations. The read profile permits repository metadata, branches, heads, commits, comparisons, trees and blobs. The write profile adds Git object creation, branch creation and non-forced branch updates. The network iframe checks concrete request paths again before attaching the token. Redirects, deletion, force-push and repository administration are unavailable.

The trusted transport can attach a token label and required literal prefix to a Vault approval. Vault validates the prefix and token characters without any provider-specific repository logic. A submitted plugin policy cannot override those fields. Existing single-repository connections remain scoped to their original path. Connecting another account profile never widens a saved single-repository grant.

### Profile access

The connector can ask for a final, exact `GET /user` on either type of connection. Only the GitHub app calling its own plugin may use it. The Supervisor rejects delegated profile reads before charging the grant, even when the same token allows delegated repository operations.

For an existing prefixed token, send `setup` with `reuse: true`, the same scope and the extra request last. Vault shows the destination and new GET path for approval. It checks the sealed grant again at approval time, preserves token version and limits, and leaves the existing grant usable if the user cancels. Reusing this approval cannot add a second read or change a previous route. Model discovery on AI connections retains its separate version rotation.

## Deploy and test

Upgrade Home, Vault, Supervisor and the broker Wasm together, including the path-specific content policies for the Vault confirmation page and Supervisor network frame. Rebuild consuming plugins with the updated client plugin crate. A cached Home can load the upgrade through **Update network**.

Run the Supervisor and Vault UI test suites, then the [Vault browser test](../Vault/e2e/http-credential.mjs). The [installed Home test](../Ai/test/home.mjs) runs against a disposable network and cloned Chromium profile. It closes the AI tab before opening the caller. Use `--debug --github` for the PsiDE debugger and repository fetch, `--game` for a Cryptopoly solo turn, and `--loopback` alone or with `--game` to use an actual local HTTP fixture. The OpenAI and GitHub tests intercept browser requests and use generated test values.
