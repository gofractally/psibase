# AI in Home

`@ai` is an installable account with a settings screen, a permission prompt and a Rust client plugin. After setup, **close AI**. An installed game can ask for a move and an editor can request function calls through the same connection. The requesting app, Home, Supervisor and Vault handle the request in the browser. Cloud providers and local servers use the browser directly. Apple Intelligence uses a sandboxed Safari Web Extension.

## Install local AI

Open **Set up local AI** in the model access screen. The [setup page](site/local.html) shows LM Studio and Ollama for Mac, Windows and Linux, as well as Apple Intelligence on Mac. It uses the current network's Supervisor origin for Ollama. The connection button selects the matching provider and suggests the local server's usual address. Confirm the actual address and port shown by your server. Review the Vault request before connecting. The setup page never probes localhost or installs software on your behalf.

## Use the on-device Mac model

Select **Apple Intelligence** and follow the [Mac setup guide](apple/README.md). The network can supply a directly downloadable companion when a verified Developer ID release is available. This works with Safari Web Extensions in Mac Dock web apps. No App Store account or API key is required for inference.

The `apple` provider serves `apple-on-device` as a chat model. Its short text requests support focused PsiDE reviews and draft edits, legal move choices and ordinary text. The provider rejects image input and tool calls. Each request starts a new native session. There is no cloud fallback. Approve a call count and duration. Exact token usage is unavailable. If you will be offline, open the application and prepare Home permissions before disconnecting. The model can work without network access in that session. A new sign-in, loading an approval page or opening uncached applications can still require connectivity.

## Add models and choose what to share

1. Sign in to Home, unlock Vault and open **AI**. Choose OpenAI, Claude, Gemini or Grok. Check the destination and routes in Vault before entering the provider key. For a local server such as LM Studio or Ollama, enter its loopback address including the port. Allow browser access from Supervisor and use a keyless OpenAI-compatible endpoint.
2. AI loads the provider’s model list. Search by name or ID, check one or more models and choose **Add selected**. Use **Add model** later to browse a saved connection or connect another provider. A connection created before model discovery needs one-time permission to read the list. Choose **Allow model discovery** and review the new GET route in Vault.
3. In **Share with an app**, choose an account or enter its name. Check the models that app may discover and save. Existing connections start private. You can also close AI, open an app and choose **Refresh models** to review the first sharing request in Home. Share only the models you want the app to know about.
4. Choose a shared model in the calling app. Home asks separately before use. Check the app, purpose, capabilities, model, call count, time limit and optional token budget. The user can share a coding model with PsiDE and a different chat model with Cryptopoly, or let either choose from several.
5. In AI, **Revoke app** ends inference grants for the app. To stop discovery too, clear the model selection and save. **Disconnect** disables one model and clears its shares. Removing a model leaves the provider key in Vault. **Forget** removes that provider connection and all its models from this device. Revoke the key at its provider to invalidate it elsewhere.

Model selections and sharing persist across Home sessions for this account on this device. Inference approval and counters last only for the current session. A saved connection indicates a matching Vault policy. Only a provider request tests key acceptance, model availability and access.

## Model discovery

Only AI’s settings view can use `list_models` and `add_models`. Opening the picker for a connected provider loads that provider’s directory. Use **Refresh** to check for changes. AI keeps the directory in the view and saves only explicit selections. The device holds one connection per provider and one loopback address. Changing that address removes the previous local models. Replacing a provider key clears sharing for its models. Extending the same key to allow listing keeps sharing and preserves the existing Vault expiry and request allowance.

The provider may list specialized models or deployments without chat, tool or image support. Listing does not run a test prompt. Each page uses one Vault HTTP request if you have set a connection limit. Discovery spends no inference approvals. If the server lacks a directory or the key lacks listing access, use **Enter a model ID manually**.

| Connection | Read-only inventory |
| --- | --- |
| [OpenAI](https://developers.openai.com/api/reference/resources/models/methods/list) | `GET /v1/models` |
| [Claude](https://platform.claude.com/docs/en/api/models/list) | `GET /v1/models` with Anthropic browser headers |
| [Gemini](https://ai.google.dev/gemini-api/docs/openai) | `GET /v1beta/openai/models` |
| [Grok](https://docs.grok.com/developers/rest-api-reference/inference/models) | `GET /v1/models` |
| [LM Studio](https://lmstudio.ai/docs/developer/openai-compat/models) and [Ollama](https://docs.ollama.com/api/openai-compatibility) | `GET /v1/models` on the approved loopback server |

The [plugin](client-plugin/src/discovery.rs) verifies the exact origin, route, auth scheme and credential version. It encodes pagination cursors and never follows provider-supplied URLs. The picker stops after 16 pages or 2,048 models and flags partial results. The saved catalog holds up to 64 models.

## Find models that fit a task

The picker and app API use provider metadata first. Where a directory supplies only an ID, AI checks the [published model catalog](client-plugin/src/model-catalog.json) for the exact provider and ID. It never assigns the price of a similar name. Refreshing the directory updates provider observations. Updating the bundled catalog requires an AI release.

Apps can call `find_models(requirements)` after sharing. It silently filters the calling app’s own list. It never asks for a larger selection or authorizes inference. For example, a coding assistant might need chat, tool calls, at least 32,000 tokens of context and limits of $2 per million input tokens and $10 per million output tokens.

```js
const requirements = JSON.stringify({
  chat: true, tools: true, minContextWindow: 32000,
  maxInputPrice: 2, maxOutputPrice: 10
});
const { ready, models } = JSON.parse(
  await plugin.call("ai_find_models", { requirements })
);
```

| Row fields | Matching rules |
| --- | --- |
| `capabilities` | Request any of `chat`, `tools`, `vision`, `structuredOutput` and `reasoning` as top-level booleans. Unknown values fail explicit requirements, including `false`. |
| `contextWindow`, `maxInputTokens`, `maxOutputTokens` | Use `minContextWindow`, `minInputTokens` and `minOutputTokens` for the corresponding bounds. A model may publish only some limits. A local model can have an active window below its advertised `maxContextWindow`. |
| `pricing.input`, `pricing.output` | Use `maxInputPrice` and `maxOutputPrice` in USD per million standard text tokens. Include `minInputTokens` to apply a published long-context tier when the requested input reaches its threshold. An unknown rate fails a price filter. |
| `metadataSource`, `observedAt`, `pricing.source`, `pricing.asOf` | Inspect the origin, provider observation time in Unix milliseconds and publication reference when available. |

Every supplied constraint must match. Leave a constraint out to tolerate missing information. Prices are estimates. Caching, billing tiers, media, individual contracts and changes to provider rates may affect the invoice. Price filtering does not enforce a spending limit. An app must still choose a compatible request format and handle provider errors.

For local discovery you may approve [LM Studio](https://lmstudio.ai/docs/developer/rest/list) to read `GET /api/v1/models`, or [Ollama](https://docs.ollama.com/api-reference/show-model-details) to read `GET /api/ps` and `POST /api/show` for up to 64 models. These additional routes stay on the chosen loopback origin. Generic OpenAI-compatible mode needs only the base routes. Changing local protocols requires new consent and clears the old local shares.

To run different players, save a separate selected `connection` per seat. Send that connection on each submission and handle approval or refusal for the affected player. Use a separate purpose for each seat that should have its own grant. Validate each response against the available legal moves.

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

// Call on an explicit user action such as Refresh models.
async fn ai_models(&self) -> Result<String> {
    own_view()?;
    ai_client_api::provider().models().await
}

async fn ai_find_models(&self, requirements: String) -> Result<String> {
    own_view()?;
    ai_client_api::provider().find_models(requirements).await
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
| `status()` | Silently return a JSON string with `ready` and `models`. Each shared model has `provider`, `model`, `formats`, `connection` and `remaining`. The first entry is also available at the top level. |
| `find_models(requirements)` | Silently return `{ready, models}` with matching shared entries. Pass a JSON object encoded as a string. |
| `models()` | Same result as `status()`. If nothing is shared and models are available, ask the user to select models in Home. |
| `submit(request)` | Validate a JSON request string, ask for permission if needed and return an opaque job ID. Successful submission reserves one use. |
| `poll(id)` | The first poll starts the provider call and waits for its result. A concurrent poll can see `running`. The terminal JSON string contains `state: "done"` and a JSON string in `reply`, or `state: "failed"` and a safe message in `error`. Only the requesting app can read it, once. |
| `cancel(id)` | Discard the caller’s job and request cancellation of any in-flight work. A provider may already have received the request. |
| `infer(request)` | Submit and wait in one call. Returns the model reply as a JSON string. AI converts Claude replies to the chat format. |

For example, a game can submit an authorized move request from its own page.

```js
const { models } = JSON.parse(await plugin.call("ai_status", {}));
// selectedConnection comes from the app's model picker.
const model = models.find(m => m.connection === selectedConnection);
if (!model) throw Error("Refresh models and choose a shared model.");
const request = JSON.stringify({
  purpose: "Choose a legal move in my current game",
  provider: model.provider,
  connection: model.connection,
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

1. AI’s settings page sends the provider and model to its own plugin. The plugin selects the destination and allowed routes, then asks Supervisor to set up a dedicated Vault slot for the provider. The user enters the secret in Vault. AI persists the provider, origin, model, connection ID, state, app sharing list and credential version in its user-specific client table. It receives no API key.
2. Supervisor identifies the user, calling plugin and originating app. AI rejects direct calls from another app’s view and nested calls whose sender and origin differ. Only AI’s own view can manage connections or grant access. The [catalog](client-plugin/src/catalog.rs) checks the caller’s share again on submission and invalidates jobs when access is withdrawn. Apps never receive other apps’ lists, local server addresses or keys.
3. AI validates each request against a fixed [provider format](client-plugin/src/provider.rs). Home opens the AI permission prompt as needed, even with the settings screen closed. The app states the purpose and controls what data it includes. Authorize only apps you trust with the data they send.
4. The first poll or direct inference call runs under the originating app’s Home session. Supervisor checks the credential version, destination, method and path against the Vault policy, then attaches the credential to the provider request. The plugin returns the successful JSON response to the requesting app. Provider error bodies are withheld.
5. Inference permissions, pending requests, prompts and results live in memory. Signing out or restarting Home ends all inference grants. Changing a connection ends the affected grants. Closing the requesting page or suspending the browser can interrupt work.

Each grant covers a single app, purpose, model connection, format, function capability and inline image capability. Choose 1, 12 or 72 requests and 1, 5 or 30 minutes. Cancelling or failing can still consume a use. A request count gives no guarantee about cost. Configure provider billing controls separately.

The plugin accepts up to four outstanding jobs per app and sixteen in total. A job must start before the grant expires and within twelve minutes of submission. Supervisor limits the provider call to ten minutes. Application and page timeouts may be shorter.

## Token limits

Enter a total token budget at approval or leave it blank. Each grant combines input and output for the approved app, purpose, model and capabilities. AI allows one outstanding job at a time per metered grant and caps output at the remaining allowance. It debits usage after each call. A final request can exceed the budget because the provider reports input afterward. Missing or invalid usage stops further calls under a metered grant. A cancelled request that already reached the provider may still cost money.

The [meter](client-plugin/src/meter.rs) counts [Claude cache reads and writes](https://platform.claude.com/docs/en/build-with-claude/prompt-caching) with input. For [OpenAI usage](https://developers.openai.com/api/docs/guides/token-counting) and compatible chat responses, it uses the reported total minus input when available so reasoning is counted once. AI shows session totals by app, provider and model, including missing reports. Multiple approved scopes have independent budgets. For a billing cap or recurring quota, use provider controls.

## Provider boundaries

* OpenAI uses bearer authentication to `https://api.openai.com` for `POST /v1/chat/completions` and `POST /v1/responses`. The plugin sets `store: false`. Provider privacy and retention terms still apply.
* Claude uses `x-api-key` for `POST https://api.anthropic.com/v1/messages`. Supervisor adds the version and browser opt-in headers for Messages and the model list only. Check [Anthropic’s browser rules](https://platform.claude.com/docs/en/manage-claude/authentication). The plugin converts chat messages, images and app-defined tools to the native format.
* [Gemini](https://ai.google.dev/gemini-api/docs/openai) uses bearer authentication for `POST https://generativelanguage.googleapis.com/v1beta/openai/chat/completions`.
* [Grok](https://docs.grok.com/developers/rest-api-reference/inference/chat-completions.md) uses bearer authentication for `POST https://api.x.ai/v1/chat/completions`.
* Local mode allows only `http://localhost:<port>` or `http://127.0.0.1:<port>` with `GET /v1/models`, `POST /v1/chat/completions` and the optional discovery routes described above. The browser and server must both permit the connection. Limit access to your own device and trusted browser origins.
* Requests are self-contained and nonstreaming. Supported features include text, inline PNG, JPEG or WebP images, app-defined function tools, structured output and model-specific reasoning options. Hosted tools, conversation and file references, arbitrary headers and remote image URLs are excluded. The API limits request and response sizes to 1 MiB each. Output defaults to 4,096 tokens and is capped at 16,384.
* The user trusts the device, Home, Supervisor, Vault, the deployed AI account and plugin, and the selected provider. The AI plugin sees requests and replies and can spend through the approved connection. Protect the AI deployment account. A compromised provider or a malicious app can misuse data the user authorizes. Use a dedicated provider project with a restricted key.

## Terminal

Open `clpsi ai` for saved models or run `clpsi ai help` for commands. The catalog belongs to the signed-in account on this client. Listing it makes no readiness check with a provider. A browser connection does not automatically become a terminal connection.

```sh
clpsi ai models
clpsi ai share pside openai/MODEL
clpsi ai unshare pside openai/MODEL
```

Replace `pside` with the requesting app and `openai/MODEL` with an entry from your catalog. Sharing allows discovery only. Start inference from the requesting app so that AI can verify its identity. When a terminal host presents an AI request, check the app, account, model, destination and purpose. Type `allow` and press Enter to grant one text call in that scope for 60 seconds, or press Esc to decline. The terminal cannot grant tools, images or repeated calls.

Connection setup, removal and provider requests require Vault-backed HTTP in the host. The generic terminal lacks that capability today, including for loopback models. In Home use the AI app and enter credentials only in Vault. No command takes a provider key.

## Build and test

From the repository root with the workspace Rust toolchain, `wasm32-wasip1` target and Node installed, run the following commands. Use a fresh release directory for each build.

```sh
export CARGO_TARGET_DIR="$PWD/build/target-plugin"
cargo build --locked --manifest-path packages/user/Cargo.toml --release \
  --target wasm32-wasip1 -p ai-client-plugin -p ai-cli-view -p pside-client-plugin
node packages/user/Ai/assemble.mjs \
  "$CARGO_TARGET_DIR/wasm32-wasip1/release/ai_client_plugin.wasm" build/ai-release
cargo test --locked --manifest-path packages/user/Cargo.toml -p ai-client-plugin -p ai-cli-view \
  --target "$(rustc -vV | sed -n 's/^host: //p')"
```

The assembler reads `ai_cli_view.wasm` beside the client plugin and installs it at `cli/cli.wasm`. The release contains the manifest, listing, icon, screenshot, terms, site, approval page, content policy and client plugin. The network supplies `/common/common-lib.js`. Deploy compatible versions of Home, Supervisor and Vault with HTTP credential support. Use the App Store to stage and activate the release for `@ai` through Files.

The optional [Home integration test](test/home.mjs) targets the disposable development network. It uses the installed apps and a simulated provider response so a live key and billable prompts are unnecessary.

Use `--provider claude`, `--provider gemini`, `--provider grok` or `--provider openai` with `--panel` or `--game`. Add `--catalog` to exercise two shared models and a third visible only to the other app. In direct mode, use `--budget` for overshoot, `--unreported` for missing counters, or `--switch` to exercise saved keys.

Run with `--loopback` to exercise the model list and inference on an actual HTTP fixture. Run with `--fallback` to check manual selection when the directory is unavailable.

Use `--lmstudio` or `--ollama` separately to exercise the optional discovery routes and strict filters. Run `--duel` with the multi-player solo preview of Cryptopoly installed to verify independent approvals, two provider connections and legal turns in a single round.

## Test on-device inference

Use the [native and WebKit tests](apple/README.md#build-and-test) on an eligible Mac with Apple Intelligence ready. The installed Home test uses the same disposable network variables and profile copy as [the provider tests](test/home.mjs). Set `APPLE_NATIVE_HARNESS` to the absolute path of the sandboxed NativeHarness executable. From the repo root run each command separately.

```sh
node packages/user/Ai/test/apple-home.mjs
node packages/user/Ai/test/apple-home.mjs --game
node packages/user/Ai/test/apple-home.mjs --absent
```

The Home checks run in Chromium. A test adapter links the production extension scripts to the native message handler. Inference runs locally after the browser disconnects. The separate WebKit check loads the actual extension in a disposable web view. Verify signed installation in Safari and the Dock web app on a clean machine before general distribution.
