# AI in Home

`@ai` is an installable account with a settings screen, a permission prompt and a Rust client plugin. After setup, **close AI**. An installed game can ask for a move and an editor can request function calls through the same connection. The requesting app, Home, Supervisor and Vault handle the request in the browser. No companion process is required.

## Connect a provider

1. Sign in to Home, unlock Vault and open **AI**. Select the model by its exact ID.
2. For OpenAI, choose **Connect OpenAI**. Check the app, destination and allowed routes in Home’s Vault dialog, then enter the project API key there. For a local model, enter your server’s loopback address with its port and choose **Connect model**. Local mode requires an OpenAI-compatible server with browser CORS access and no authentication on its local endpoint.
3. Wait for the active model to appear. Close AI and open a connected app. In PsiDE choose the model marked **@ai**. Review the app, purpose, capabilities, call limit and duration in the permission prompt.
4. To end one app’s permissions, open AI and choose **Revoke app**. **Disconnect all** ends access and keeps the saved connection. **Reconnect** reuses it. **Change model** selects a model for all apps and clears existing permissions. Switching providers replaces the saved connection.
5. **Forget in Vault** deletes the saved connection on this device. To invalidate a key at its provider, revoke it there too.

The model selection persists across Home sessions. App permissions do not. If Vault is locked or a connection was replaced, unlock it or reconnect before requesting a model. The connected indicator checks the saved configuration. Only a provider request tests model availability and the provider’s acceptance of the key.

## Add another application

Declare a dependency on `ai` in the consuming app's `psibase.json`, with a reason that describes the actual use. For example, a game may say “Ask your model to choose one of the legal moves you provide.” App installation and inference approval are separate decisions.

Use the Rust interface in [client-plugin/api](client-plugin/api/src/lib.rs). In this workspace, add an `ai-client-api` path dependency. A project using only the pinned plugin SDK can vendor that one source file as a Rust module alongside `psio` and `psibase_client_plugin`. The `provider()` function returns a proxy that calls the AI account through the supervisor.

Expose narrowly scoped methods in the consuming app's own plugin. Require its own view as the caller. The plugin can build the request from structured inputs. For a game this could be a list of legal moves, with no private player state. A browser view can only invoke its own plugin. PsiDE's [client plugin](../PsiDE/client-plugin/src/lib.rs) provides the forwarding example.

```rust
// Inside the consuming plugin's ApiHandler. Declare these signatures in
// interface! as well. own_view is the app's guard on service, origin and sender.
async fn ai_status(&self) -> Result<String> {
    own_view()?;
    ai_client_api::provider().status().await
}

async fn ai_submit(&self, request: String) -> Result<String> {
    own_view()?;
    ai_client_api::provider().submit(request).await
}

async fn ai_poll(&self, id: String) -> Result<String> {
    own_view()?;
    ai_client_api::provider().poll(id).await
}

async fn ai_cancel(&self, id: String) -> Result<()> {
    own_view()?;
    ai_client_api::provider().cancel(id).await
}
```

The caller must preserve the structured error from `submit` or `infer`. Home uses it to display the approval page, then retries the pending call after a decision. A caller should never retry a decline automatically. Keep a reference to the original Home user and session number. On a session change, discard previous answers and cancel any local work.

| AI plugin method | Meaning |
| --- | --- |
| `status()` | JSON string with `ready`. A connected model adds `provider`, `model`, `formats` and `remaining` (the maximum calls an app can request per grant). |
| `submit(request)` | Validate a JSON request string, ask for permission if needed and return an opaque job ID. Successful submission reserves one use. |
| `poll(id)` | The first poll starts the provider call and waits for its result. A concurrent poll can see `running`. The terminal JSON string contains `state: "done"` and a JSON string in `reply`, or `state: "failed"` and a safe message in `error`. Only the requesting app can read it, once. |
| `cancel(id)` | Discard the caller’s job and request cancellation of any in-flight work. A provider may already have received the request. |
| `infer(request)` | Submit and wait in one call. Returns the raw model reply as a JSON string. |

For example, a game can submit an authorized move request from its own page.

```js
const model = JSON.parse(await plugin.call("ai_status", {}));
if (!model.ready) throw Error("Connect a model in AI first.");
const request = JSON.stringify({
  purpose: "Choose a legal move in my current game",
  provider: model.provider,
  format: "chat",
  input: {
    model: model.model,
    messages: [{ role: "user", content: "Return one move from [pass, buy]." }]
  }
});
const id = await plugin.call("ai_submit", { request });
const result = JSON.parse(await plugin.call("ai_poll", { id }));
if (result.state !== "done") throw Error(result.error || "No move received.");
const response = JSON.parse(result.reply);
// Validate the returned move against the current game rules before applying it.
```

[PsiDE’s browser client](../PsiDE/ide/ai-client.mjs) handles cancellation, Home account changes and native function calls. Each app must check model replies and validate tool names and arguments before acting on them. AI has no authority to run another app’s tools.

## Data flow and permissions

1. AI’s settings page sends the provider and model to its own plugin. The plugin selects the destination and allowed routes, then asks Supervisor to set up the `ai-model` connection. The user enters the secret in Vault. AI persists the provider, origin, model, connection ID, state and credential version in its user-specific client table. It receives no API key.
2. Supervisor identifies the user, calling plugin and originating app. AI rejects direct calls from another app’s view and nested calls whose sender and origin differ. Only AI’s own view can manage connections or grant access.
3. AI validates each request against a fixed [provider format](client-plugin/src/provider.rs). Home opens the AI permission prompt as needed, even with the settings screen closed. The app states the purpose and controls what data it includes. Authorize only apps you trust with the data they send.
4. The first poll or direct inference call runs under the originating app’s Home session. Supervisor checks the credential version, destination, method and path against the Vault policy, then attaches the credential to the provider request. The plugin returns the successful JSON response to the requesting app. Provider error bodies are withheld.
5. Permissions, pending requests, prompts and results live in memory. Signing out, changing the connection or restarting Home ends existing permissions. Closing the requesting page or suspending the browser can interrupt work.

Each grant covers a single app, purpose, model connection, format, function capability and inline image capability. Choose 1, 12 or 72 requests and 1, 5 or 30 minutes. Cancelling or failing can still consume a use. A request count gives no guarantee about cost. Configure provider billing controls separately.

The plugin accepts up to four outstanding jobs per app and sixteen in total. A job must start before the grant expires and within twelve minutes of submission. Supervisor limits the provider call to ten minutes. Application and page timeouts may be shorter.

## Provider boundaries

* OpenAI uses bearer authentication to `https://api.openai.com` for `POST /v1/chat/completions` and `POST /v1/responses`. The plugin sets `store: false`. Provider privacy and retention terms still apply.
* Local mode allows only `http://localhost:<port>` or `http://127.0.0.1:<port>` and `POST /v1/chat/completions`. The browser and server must both permit the connection. Limit access to your own device and trusted browser origins.
* Requests are self-contained and nonstreaming. Supported features include text, inline PNG, JPEG or WebP images, app-defined function tools, structured output and model-specific reasoning options. Hosted tools, conversation and file references, arbitrary headers and remote image URLs are excluded. The API limits request and response sizes to 1 MiB each. Output defaults to 4,096 tokens and is capped at 16,384.
* The user trusts the device, Home, Supervisor, Vault, the deployed AI account and plugin, and the selected provider. The AI plugin sees requests and replies and can spend through the approved connection. Protect the AI deployment account. A compromised provider or a malicious app can misuse data the user authorizes. Use a dedicated provider project with a restricted key.

## Build and test

From the repository root with the workspace Rust toolchain, `wasm32-wasip1` target and Node installed, run the following commands. Use a fresh release directory for each build.

```sh
export CARGO_TARGET_DIR="$PWD/build/target-plugin"
cargo build --locked --manifest-path packages/user/Cargo.toml --release \
  --target wasm32-wasip1 -p ai-client-plugin -p pside-client-plugin
node packages/user/Ai/assemble.mjs \
  "$CARGO_TARGET_DIR/wasm32-wasip1/release/ai_client_plugin.wasm" build/ai-release
cargo test --locked --manifest-path packages/user/Cargo.toml -p ai-client-plugin \
  --target "$(rustc -vV | sed -n 's/^host: //p')"
```

The release contains the manifest, listing, icon, screenshot, terms, site, approval page, content policy and client plugin. The network supplies `/common/common-lib.js`. Deploy compatible versions of Home, Supervisor and Vault with HTTP credential support. Use the App Store to stage and activate the release for `@ai` through Files.

The optional [Home integration test](test/home.mjs) targets the disposable development network. It uses the installed apps and a simulated provider response so a live key and billable prompts are unnecessary.
