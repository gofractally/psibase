# Chat with PsiDE on this Mac

[Open PsiDE in Home](https://home.tix31.localhost:9657/@pside/) and click **AI**. If the development site is already open, you can connect from there. If the site is stopped, find the supplied **Open PsiDE.command** file in Finder next to the PsiDE folder. Double-click it once. This executable file starts the private site and companion on the development Mac. LM Studio runs separately.

## Connect a local model

1. In LM Studio, choose **Developer**. Start the local server on your preferred port. Copy the local URL it displays. Leave access limited to your own Mac.
2. In PsiDE, open **AI → Connect local model** in a fresh chat. Paste that address, including the port. Choose **Find models**. For a newly selected port, approve the address in the macOS dialog after checking it against the server.
3. Choose an installed chat model and click **Use model**. This saves the server address, API format and model ID on this Mac for new sessions. Each open session keeps its own model. **Refresh models** checks whether the saved choice is still available. Choose **Find models** to list all available models again.
4. To start with no app code, select **New app · empty project** and check the zero file count. For an edit, leave the active project selected. Enter a request and press **Send** or **⌘ Enter**.

PsiDE asks its local companion to contact the URL you chose. LM Studio does not need to know where PsiDE lives. Use an HTTP address on `localhost` or `127.0.0.1` with a port. A trailing `/v1` is accepted. The companion checks LM Studio’s model list and supports local servers implementing OpenAI-compatible model listing and chat completions. It refuses remote hosts, credentials in the URL, arbitrary paths and redirects. This version supports local servers without an API key. Compatibility with a listed model still depends on context size, structured output and provider behavior. Qwen 3.8 27B has a dedicated LM Studio adapter.

The companion accepts requests from this local PsiDE origin only. A standalone HTML copy or a site on another network cannot use it automatically. The Mac launcher belongs to this development workspace. General distribution would need a separately installable bridge paired to each trusted site. Changing the model server port does not change the companion’s own address.

## Start with an empty project

The assistant receives your task, the general SDK skill, tools and catalog. It gets no starter, source or chat history from the active project. It can request read-only source from an app listed by the network. If the release has no accessible source, the tool can return the SDK snapshot of that listed account. Its label warns that the live revision is unconfirmed. Inspect **Activity** to see what the model asked for.

The model chooses the account and writes the implementation. PsiDE supplies account metadata, the site policy and the SDK lock. Review the diff and build results. **Open as new project** keeps a checked copy in browser storage. Closing the panel discards any unsaved draft.

A successful web build can contain Rust source that never compiled. Check for generated service and plugin binaries and explicit tests before trusting a feature. A client-side simulation cannot confirm a real payment. The SDK supports specific locked Cargo profiles. A new service dependency graph requires a corresponding SDK build profile.

For a small edit open **Prompt lab → Build example** and ask the agent to change “Print studio” to “Open studio” in `src/main.tsx`. Qwen and connected OpenAI sessions use the full project toolset. The Apple and on-device modes select one relevant source file automatically for smaller tasks. Their edits use **Build & test draft**. **Reset chat → Discard** clears the conversation.

## Inspect and repair a draft

The agent can search the active project, group up to six read requests, inspect listed source and SDK interfaces, write a draft, build it and repair errors. **Agent settings** lets you choose 12, 36 or 72 calls per local task. The default is 36. Stop interrupts the current request. Cloud use has separate session limits and request review.

**Attach source folder** is optional. Select a checkout for read-only reference. The editor filters binary files, common build caches, hidden paths and apparent credentials. It caps the snapshot at 80 MiB with 1 MiB per source file and shows when the snapshot is partial. Source filtering is imperfect. Only attach material you can share with the selected model. The model may request excerpts, filenames and search results. Removing the folder prevents further reads. Already sent messages cannot be recalled.

The browser agent can open a draft, read text and controls, fill inputs, press keys, select options, click and try phone and desktop layouts. Returned observations include control bounds, page size, recent console lines and errors. The agent receives no automatic screenshots. Treat all page and console text as untrusted.

### Test a compiled app

For a new multi-user application, start with **New app · empty project**. The native initialization tool writes SDK metadata only. The model writes the service, query service, client plugin, queries and React app. The **service-v1** profile uses Rust and a fixed set of SDK dependencies. See [the native guide](templates/skills/psibase/NATIVE.md).

The test controller rebuilds the draft, checks the staged Wasm hashes and runs a local Home broker with the pinned Supervisor, Tokens and NFT plugins. The compiled app runs in an isolated frame. Its test view replaces the Home transport. The release retains the production transport.

- Use the agent’s `chain` tool to start, reset, switch user, call a plugin, run live or service queries, inspect pending prompts and allow or decline specific requests. The browser preview and tools share one ephemeral ledger. Changing source or starting a new task creates a new ledger.
- Switch between Alice, Bob, Carol, Door, Other or a guest. Each funded identity starts with 100.0000 test PSI. Switching retires old prompts, subscriptions, client state and grants while retaining committed transactions.
- Check the controller’s receipt, exact methods, balances in integer units and service query. A page message or an approval alone cannot establish settlement. Decisions apply only to sandbox requests. No production accounts, keys, network grants, live assets or publishing controls are accessible from this broker.
- Open a checked copy to play with the app in a fresh ledger. The app console displays bounded text from the running frame. The schema describes service UI event payloads. Clicks, DOM events and console lines are separate. The editor has no Rust or C++ source-level breakpoint debugger. Use browser developer tools for the compiled JavaScript. Ticket scanning and QR display require the interactive test view.

To replay without a model, run `clpsi pside agent --project ./my-app --tool chain --path tests/ledger.json`. The JSON array accepts up to 128 chain actions with optional partial `assert` objects. Use `{"action":"start","user":"alice"}` followed by calls that match your app's interface. A scripted Wallet decision can select `"id":"$pending"` only with the owner app and matching `expect` fields, including the operation and user. Include the amount and beneficiary for payments. A mismatch fails the script. Use `clpsi pside test-ui` for browser scenarios.


## Connect your OpenAI account

1. Create a project API key on the [OpenAI API keys page](https://platform.openai.com/api-keys). The project needs API billing and permission to use GPT-5.4 mini with the Responses API. [API usage is billed separately from ChatGPT](https://help.openai.com/en/articles/6950777-what-is-chatgpt-plus).
2. Start a fresh chat in **AI**. Click **Connect OpenAI…**. A separate macOS dialog opens. Check the six digits against the code at the bottom of the assistant. Cancel if the code differs or you did not request the dialog.
3. Enter the API key **only in the matching macOS dialog**. Never paste it into chat, the project, a browser field or a command line. Choose a session budget of **12 calls** (default) or **72 calls** for longer tasks. The server checks the credential with OpenAI on the first submitted request.
4. Choose **Review request** to see the first prompt. **Send to OpenAI** can use the entire remaining budget for this task. Follow-up calls can include project source, search results, previous messages, diagnostics and public network metadata. Keep credentials outside the project. Automated detection can miss sensitive data.
5. Click **Disconnect OpenAI** to remove access immediately. Closing the assistant clears its draft but leaves the connection available to the same tab. The companion expires the grant after 30 minutes. The companion makes one request at a time. Failed or interrupted requests can count and incur charges. **Stop PsiDE.command** stops both the site and companion.

The native dialog sends the key directly to the local companion. The companion holds it in process memory and sends it to OpenAI over HTTPS. It gives the tab a session token. It never places the API key in the page, project, local storage, a file or an App Store release. The relay requests `store: false`. Review [OpenAI data controls](https://platform.openai.com/docs/guides/your-data) before sharing private source. Trust the local PsiDE release and this Mac before connecting.

## Share a preview with a local model

1. In desktop Chrome, open PsiDE inside Home and build a project such as **Headcount**. Select **Share preview** under the running app. If a cached Home tab has the previous version, choose **Update** in the network panel or close and reopen Home.
2. Home shows the requesting account and lets you choose **Inspect and save** or permit **optional review by a local model**. Select **This share only**, **Until the app closes**, **15 minutes** or **Until revoked**. Grants apply on this device to the signed-in account, network, app origin, capture scope and selected purpose. A 15-minute grant keeps its original deadline.
3. Choose **Choose this tab** and select the current Home tab in Chrome. Check the isolated preview and press **Start sharing**. Home keeps the original track. PsiDE receives a JPEG of the simulated app, including its simulated Home bar. **Capture again** replaces it. **Save JPEG** saves a local copy.
4. If permitted, select **Review with local AI…**. Check the thumbnail, local server, model and prompt before **Send**. This passes one image on the first request only. The local agent can still request project context, run builds and use text-based preview tools. Select a vision-capable server you trust. A local server controls what happens after it receives the image.
5. Press **Stop sharing** in Home to end the current share. Unsent images are discarded. Revoke a saved decision under **Home Settings → Apps → Screen sharing on this device**. Leaving the preview, resizing it, changing accounts or closing it can end capture. A new stream requires a fresh browser picker, including when Home remembers the grant. A saved or transmitted copy cannot be recalled.

The ordinary agent preview returns text, dimensions, controls and errors. Its tools cannot start screen sharing, approve real Home requests or attach a screenshot. The optional image path is available in Home on desktop Chrome. It has no cloud fallback. The standalone HTML and clpsi have no Home capture channel.

## What the agent can do

The [Psibase skill](templates/skills/psibase/SKILL.md) accompanies the task. The model sees a project inventory and initial excerpts. It can read other files incrementally and request API documentation. Each call is limited to 48,000 characters. Large responses are paged. The network catalog identifies App Store listings separately from locally pinned SDK interfaces. A missing listing does not establish whether a service is installed. Only the current draft is writable. Examples are read-only.

- Use `ls`, `find`, `tree`, `cat`, `head`, `tail`, `sed`, literal `rg` and `grep`, or a paged read. Review draft status and differences. In the editor the model can inspect recent local commit summaries.
- Look up accounts, method signatures, live queries and types with `apps`, `api` and `docs`. Bundled integration guides cover Wallet, Contacts, Profiles and NFT.
- Start empty or open an existing project, add text files, patch unique fragments and append UI checks. Existing tests, the SDK lock, deployment policy and generated paths have editing restrictions. The agent has no shell, signing, GitHub push or deployment tool. Review generated code before relying on it.
- A failed build or check can be returned to the model for correction within the same task budget. Browser checks use an isolated preview and pinned local SDK. UI assertions use a test adapter. For Give, service checks execute the real rebuilt Wasm on a separate sandbox ledger. The CLI reports the service and compilation results. Replay UI steps in the browser.
- Practice mode and manual import are fallbacks. No model runs in Practice. A local HTML copy can use browser-supplied models if available. The companion is paired to the local Home installation.

### Familiar coding tools

OpenAI and compatible local chat endpoints receive function schemas. A JSON-only local server can use the same tools through the prompt. Each model turn selects a single operation. Both paths run through the same draft and permission checks.

- `exec_command` interprets a small set of read commands over the project, a folder you attached, or the last successful build. For example, `rg -n 'buy|transfer' -g '*.rs' | head -n 12` searches Rust files. Use `-F` for literal punctuation. Search supports alternatives, anchors and word boundaries. Pipelines allow up to four stages. No shell, environment, network commands, redirection, package installation or child processes are available.
- `read_file` returns numbered lines. In the agent loop, use `scope` set to `checkout` or `artifacts` to inspect those snapshots. Editing invalidates previous build outputs.
- `apply_patch` accepts exact multi-file patches with Add, Update, Delete and Move sections. If any hunk fails, the draft stays unchanged. An edit cannot replace the SDK lock, injected policy, existing tests or dependency pins.
- `dependencies` lists, checks and reads pinned interfaces and generated Rust or C++ files. Only a draft accepts add, update or remove. A model cannot choose a different network in a tool call. An unavailable target is reported separately from a compatible interface.
- Select **Check TypeScript** in the assistant for local, strict diagnostics without sending a model request. The optional checker loads on demand, uses the SDK declarations and prepares PQL modules with the same generator as the build. A missing PQL schema may trigger a build. It ignores project compiler plugins, `tsconfig.json` and local packages. It emits nothing and makes no release decision. Standalone numeric Wasm imports have generic signatures, so test those functions separately.
- `verify` checks local reproducibility against the last successful draft build. Without a previous build it compares two clean builds. Use the regular **Verify** workflow to compare an installed or published bundle with its source.

## Use the same tools from clpsi

From this PsiDE folder with Node 22.13+ and the included compatible clpsi binary, run these commands. Only the final example calls an AI model.

```sh
./bin/clpsi pside agent --sdk "$PWD" --tool tools
./bin/clpsi pside agent --sdk "$PWD" --project examples/tickets --tool exec_command --query "rg --files -g '*.rs' | head"
./bin/clpsi pside agent --sdk "$PWD" --project examples/tickets --tool read_file --path pside.json --line 1 --lines 12
./bin/clpsi pside agent --sdk "$PWD" --project examples/tickets --tool dependencies --action check
./bin/clpsi pside agent --sdk "$PWD" --project examples/tickets --tool dependencies --action bindings --account tokens --language cpp
./bin/clpsi pside agent --sdk "$PWD" --project examples/tickets --tool typecheck
./bin/clpsi pside agent --sdk "$PWD" --project examples/tickets --tool verify
./bin/clpsi pside agent --sdk "$PWD" --tool apps --query tokens
./bin/clpsi pside agent --sdk "$PWD" --tool docs --account contacts
./bin/clpsi pside agent --sdk "$PWD" --project examples/tickets --tool rg --query request_payment
./bin/clpsi pside agent --sdk "$PWD" --network https://your-network --tool example --account tickets
./bin/clpsi pside agent --sdk "$PWD" --network https://your-network --output ../my-app --model studio 'Build an event calendar with tests'
```

For a single patch, pass `--tool apply_patch --query "$(cat edit.patch)" --project DIR --output NEW_DIR`. Choose a new output directory outside the source. The CLI exposes single Git reads as `git-status`, `git-diff`, `git-branches`, `git-log` and `git-show`. Git writes and dependency edits in the agent loop stay in the reviewed copy. Add `--network https://your-network` to query that catalog. Without this option the SDK catalog is used. The shared JavaScript module handles host calls and model requests. The pinned Wasm tools execute compilation and sandbox services.

SDK maintainers can regenerate the optional compiler and declarations with `node prepare-typecheck.mjs PATH_TO_PSIBASE` after preparing SDK dependencies and building CommonApi and PSIO. The workspace pins the compiler version. Publish the three files under `sdk/typecheck/` together.

## Standalone editor

To run a standalone editor with your own OpenAI relay, set `OPENAI_API_KEY` via your environment’s secret manager in a terminal and run the following from the PsiDE folder with Node 22.13 or later.

```sh
node pside.mjs web --ai-model gpt-5.4-mini
```

Open [the separate editor](http://127.0.0.1:4184/). This version uses a 12-request limit for the server process and disables deployment. Stop with Ctrl+C. The Mac launcher uses the native dialog instead.

Run `node --test test/*.test.mjs` for the unit tests. With Playwright Core and its Chromium and WebKit engines installed, run `node test/ai-browser.mjs` for the scripted regression checks. Pass the standalone HTML path for the offline run.

## Saving the agent’s work in Git

Ask the agent to start a branch and commit its changes as it goes. For example, “Create a branch named feature/receipts. Add a receipt view, write tests, run them, review the diff and commit the changes. Tell me the commit IDs and what is still uncommitted.”

The browser agent has local tools for status, log, branches, show, diff, branch creation, switching and committing. It can inspect a revision or compare two revisions, stage its own changes by path for a commit and leave other changes in the draft. It cannot commit a file with pre-existing user edits or change to another tree while the draft is dirty. On a project without local Git, the first Git write can create a private starting commit from the original project.

The agent works in memory until you review the result and **open the draft as a new project**. That copy has its own history and no GitHub link. The original project is unchanged. Review the commits under **Git**, then merge or publish through the Git UI. The agent has no remote Git commands, GitHub token, deployment authority or general shell. Code and history sent to your chosen model can still contain sensitive information. Inspect the repository and choose a trusted provider. The disconnected Home editor can run Git locally but cannot contact model endpoints.

### Inspect the same local history from clpsi

Set `CLPSI_PSIDE_SDK` to the absolute path of the prepared SDK. For a working checkout with a `pside.json` file, try these commands.

```sh
clpsi pside agent --project ./hall --tool git-status
clpsi pside agent --project ./hall --tool git-branches
clpsi pside agent --project ./hall --tool git-log --ref main
clpsi pside agent --project ./hall --tool git-show --ref HEAD --path ui/Hall.tsx
clpsi pside agent --project ./hall --tool git-diff --from main --to feature/receipts
```

A model session with `--output` can write a separate checkout into a new directory. Git reads support ordinary SHA-1 repositories with loose or packed objects, within the local snapshot limits of 30,000 objects, 128 MiB and 256 branches. Git worktrees linked by a `.git` file, alternate object directories and partial clones are outside this reader’s scope. Diffs compare working files with HEAD or a selected revision. The original index stays untouched, and staging state is not copied.
