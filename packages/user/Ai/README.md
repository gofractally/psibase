# AI in Home

`@ai` is an installable account with a browser site, an approval page and a Rust client plugin. Its state lives in the signed-in Home supervisor. It has no on-chain prompt table, model inference service or signing authority. A local companion connects to a chosen provider and holds the provider credential. A game can ask for a move and an editor can ask for tool calls using the same connection.

## Connect

1. Open **AI** in Home on the development network. Start the matching local companion. The development build pins the AI origin to `https://ai.tix31.localhost:9657` and the companion to `https://bridge.tix31.localhost:9667`.
2. For a local model, enter the address and port shown by the model server, choose **Find models**, then choose **Connect model**. For OpenAI, choose **Connect OpenAI**, compare the displayed code to the native Mac dialog, then enter the project key in that dialog and choose a request limit. Never paste a provider key into an app.
3. Leave AI open in Home. Switch to the requesting app. In PsiDE, open the assistant and select the provider marked **@ai**. Refresh models if necessary. Review the requesting account, declared purpose and capabilities in Home's AI approval window.
4. Allow once or select a session budget. Revoke an app or disconnect all from AI. A new connection needs new grants.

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
| `status()` | JSON string with `ready`. A connection adds `provider`, `model`, `formats`, `remaining` and `expires` (Unix milliseconds). |
| `submit(request)` | Accept a JSON request string, ask for permission if needed and return an opaque job id. |
| `poll(id)` | JSON string. The state is `queued`, `running`, `done` with a JSON string in `reply`, or `failed` with a safe message in `error`. Only the requesting app may read it. Reading a terminal result consumes it. |
| `cancel(id)` | Forget the caller's job, including a pending reply. Cancellation cannot retract a request already received by a provider. |
| `infer(request)` | Short-call convenience method. Returns the raw provider reply as a JSON string. Use the job API for long requests because the page RPC times out after 120 seconds. |

A request sent through those forwarding methods might look like this.

```js
const model = JSON.parse(await plugin.call("ai_status", {}));
if (!model.ready) throw Error("Connect a model in AI first.");
const request = JSON.stringify({
  purpose: "Choose a legal move in my current game",
  provider: model.provider,
  format: "chat",
  input: {
    model: model.model,
    messages: [{role: "user", content: "Return one move from [pass, buy]."}],
    max_completion_tokens: 256
  }
});
const id = await plugin.call("ai_submit", {request});
// Poll with a delay and a deadline. The example in PsiDE also handles aborts.
```

[PsiDE's browser client](../PsiDE/ide/ai-client.mjs) shows a complete polling loop and native tool calls. Treat every model reply as untrusted input. A game must check that the requested move is still legal. An editor must validate function names and arguments before calling its own tools. AI cannot execute a function in another app.

## Scope and limits

* The supervisor stamps origin, sender and user. AI rejects forwarded requests where sender and origin differ, direct cross-app page calls and attempts to manage connections outside its own view. The plugin binds decisions to the signed-in user, requesting app, purpose, request format, tool capability, inline image capability and current connection. A caller can pin the exact model from `status`. Switching providers or reconnecting clears all decisions and jobs.
* The purpose text comes from the requesting app. AI cannot independently establish intent, or detect arbitrary information encoded in text. Authorize only apps you trust with the data they send.
* Choose 1, 12 or 72 requests and 1, 5 or 30 minutes, always capped by the active connection. The companion also enforces a cloud budget of 12 or 72 requests. A call count is not a dollar limit. A failed or cancelled job can consume a call. Configure spending limits with the provider.
* Jobs run one at a time. Up to four per app and sixteen total can be outstanding. A queued request must start before approval expires. Provider requests time out after ten minutes. Completed replies are discarded after two minutes. A minute without a heartbeat from the AI tab ends the plugin connection. Closing the tab, signing out, suspending the browser or restarting Home can interrupt work.
* Both providers support nonstreaming chat completions. OpenAI also supports Responses. The companion passes native function schemas, structured output, inline images and supported reasoning settings. Requests and replies are capped at 1 MiB each, and requested output at 16,384 tokens. Local servers must implement compatible endpoints. Provider-specific features vary by model. The explicit field lists are in [ai-provider.mjs](../PsiDE/ide/ai-provider.mjs).
* There is no general HTTP proxy, persistent conversation reference, hosted file lookup, hosted tool execution or arbitrary remote image fetch. Use self-contained inputs. These restrictions protect other callers sharing one billing account. Cloud calls request `store: false`, which does not replace the provider's own data handling policy.

## Trust boundaries and deployment

The user's device, Home, supervisor, network software, the deployed AI site and plugin, companion and configured model provider are trusted. An attacker controlling the AI origin could spend an authorized session or read prompts. Protect the deployment account with signing keys. Never use an account with unrestricted authorization for this service. The companion checks exact Host and Origin, limits access by path and requires an unguessable per-session token. Only the trusted AI page gets the token for the shared connection. The bearer key remains inside the native companion process. The AI page can read prompts and responses. Network origins and CORS distinguish browser apps and do not authenticate arbitrary processes already running on the device.

The shared companion implementation is in [ai-companion.mjs](../PsiDE/ide/ai-companion.mjs). The local development build runs the AI handler and the editor's pre-existing local-only handlers on one loopback listener with separate origins and session maps. Only AI's handler receives the native cloud key prompt in this configuration. Standalone CLI integrations are separate. For another network, configure the trusted origins, certificate, port and site content policy together. A trusted, matching companion is required.

## Build and test

From the repository root with the workspace Rust toolchain, `wasm32-wasip1` target and Node installed, run the following commands. Use a fresh release directory for each build.

```sh
export CARGO_TARGET_DIR="$PWD/build/target-plugin"
cargo build --locked --manifest-path packages/user/Cargo.toml --release \
  --target wasm32-wasip1 -p ai-client-plugin -p pside-client-plugin
node packages/user/Ai/assemble.mjs \
  "$CARGO_TARGET_DIR/wasm32-wasip1/release/ai_client_plugin.wasm" build/ai-release
cargo test --locked --manifest-path packages/user/Cargo.toml -p ai-client-plugin
node --test packages/user/PsiDE/ide/test/ai-provider.test.mjs \
  packages/user/PsiDE/ide/test/ai-companion.test.mjs
```

The output contains the manifest, listing, icon, screenshot, terms, site, approval page, content policy and client plugin. The network supplies `/common/common-lib.js`. Keep the companion and private settings outside the release folder. On the destination network, stage the folder in Files, activate it and list it as `@ai` through the App Store. The CLI equivalents for a signing account use the same directory and network configuration.

```sh
psibase files upload --sender ai -s "$AI_SIGNING_KEY_FILE" build/ai-release
psibase files deploy --sender ai -s "$AI_SIGNING_KEY_FILE" build/ai-release
psibase files list --sender ai -s "$AI_SIGNING_KEY_FILE" build/ai-release
```

The optional [Home smoke test](test/home.mjs) uses a copy of the disposable `marina42` browser profile on `tix31.localhost:9657`, a real companion session with a configured local server, installed AI and PsiDE, and simulated responses only at `/ai/infer`. The dedicated fixture exports `PROFILE`, `WALK_NAME`, `PSIBASE_CA`, `PSIBASE_HOST`, `PORT`, `PLAYWRIGHT_CORE` and `CHROME`. The test refuses any other network or account. Supplying `AI_TEST_OUTPUT` keeps screenshots in that directory. The optional `--add-to-test-account` flag installs AI for the disposable account if needed.

```sh
node packages/user/Ai/test/home.mjs
node packages/user/Ai/test/home.mjs --panel
node packages/user/Ai/test/home.mjs --debug
```

The first test checks approval, denial, model mismatch, direct and queued calls, cancellation, revocation and disconnect. The panel test sends a prompt from the assistant UI, requests a workspace listing with a native function call, verifies that the next turn receives the listing and asks PsiDE to finish and run its local build check. It never submits a live model prompt.

The debug variant exercises the assistant with a real compiled C++ starter. The simulated provider requests a breakpoint, reads the argument from the next model request, steps and checks the return value.
