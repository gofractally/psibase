# GitHub for Home

The `github` app owns GitHub.com credentials. Its view lets you connect repositories in Vault, inspect branches and manage access. Its client plugin implements a closed set of Git operations usable from other installed applications even when the GitHub page is closed. No service, companion process or local token file is required.

## Connect once

Choose **All repositories this token can access** or **One repository only**. To limit the connection to one repository, enter its GitHub URL or `owner/repository`. Select **Fetch only** or **Fetch and push**, then **Add token in Vault**. Review the request and paste your fine-grained token only in Vault. The connection cannot expand the permissions GitHub gave the token.

The repository list shows what this connection can access. An all-repositories grant also follows future changes in the token’s coverage. Keep the connection broad and approve a single repository at a time if you prefer. Each app needs its own grant. Removing one repository grant leaves an independently approved all-repositories grant in place.

When an app requests access, Home opens GitHub. Verify the requesting account, repository and scope before granting access. Choose **Return** to continue. Later use **Revoke** for one app or **Disconnect** for everyone on this device. Previously transmitted requests may still complete. Revoke the original token on GitHub to invalidate it everywhere.

Existing PsiDE-owned credentials cannot transfer between owners. Issue a separate repository token for this app and revoke the old token on GitHub when no longer needed. Public GitHub access and temporary credentials in the standalone local editor are unaffected.

## Explore your repositories

After Vault closes, the owner view loads the first 100 repositories. Use **Load more repositories** to continue. Choose an organization or personal owner, filter by visibility or language, and select a repository. The branch menu, folder trail and **History** let you read files at a specific revision. Text previews are limited to 1 MiB. README previews render a safe Markdown subset without loading external images or executing embedded HTML.

Previously saved repository credentials still work. **Connect profile** asks Vault to permit one additional authenticated GET to GitHub's user endpoint. The same credential and existing app permissions stay in place. GitHub shows the identity of the account connection, or the first saved single-repository connection if there is no account connection. Only the numeric account ID is used to request the public avatar from GitHub's avatar host, without a referrer.

## Clone to local Git

Open a repository, choose a branch, then choose **Clone to Git** and confirm a new local name. The first clone may require **Request access in Git**. Approve repository creation for GitHub, return and choose **Clone**. The Git app stores the branch under the GitHub app’s namespace for this Home user, network and browser. Existing branches cannot be overwritten. The clone uses Git objects verified against their original IDs and includes history reachable from the selected branch.

GitHub REST can omit original commit bytes. The importer stops on incomplete history, unsupported file modes or transfer limits (512 commits, 12,000 objects, 96 MiB, 4,500 requests). Use a native Git checkout or exact Git bundle for those repositories.

## Confirm a GitHub identity

1. In the initiating client plugin, call `provider().authorize_identity()` in response to a user action. Open `dock.open("github", "/?request=" + id)` in your view.
2. GitHub reads the authenticated profile directly from [GitHub](https://docs.github.com/en/rest/users/users#get-the-authenticated-user), displays the exact login and numeric ID, and asks to share them once. The user may decline.
3. In the same plugin, use `provider().poll(id)` until the request is complete. For a successful answer inspect `identity.provider`, `identity.id` (decimal string), `identity.login`, `identity.checkedAt` (milliseconds), `account` (Home user), and `audience` (your app). Use the provider and numeric ID as your account reference. Logins can change.

A successful poll consumes the answer. Requests expire after five minutes. Signing out or changing credentials invalidates the review. The answer is an authenticated client-plugin response within this Home session. A copied response is unsuitable for proving identity to an external server or smart contract. No access to repositories, private email, tokens or future lookups follows from sharing an identity.

## Integration

Declare `github` as a dependency and import [github-client-api](client-plugin/api/src/lib.rs) from your own client plugin. Guard methods called from the page to accept only your own view. The broker must identify the immediate sender and initiating app as the same installed application. Forward typed calls, never credentials.

1. `provider().status(repo)` is silent. An unshared repository returns the same missing response as an unknown one.
2. On an explicit user action, call `authorize(repo, write)`. The result is a random 32-hex-digit request id. Open `dock.open("github", "/?request=" + id)` from the caller. The GitHub plugin resolves the id to the authenticated caller, repository and scope. No account, scope or key is taken from the URL. Vault configuration requires GitHub to be the foreground app.
3. `poll(id)` returns a JSON string containing `pending: true`, a denial, or a ready grant. Requests expire after ten minutes and are discarded at sign-in. The caller may also refresh via `status`. A ready reply includes `write` and an opaque app grant. Each grant is specific to this Home user, device, app, repository and Vault version. Replacing the credential invalidates all grants for it.
4. `execute(repo, grant, job, operation)` takes a fresh 32-digit lowercase hexadecimal job id and a JSON-encoded operation. The result contains HTTP status, selected pagination headers and the successful response body as a string. Non-success response bodies are withheld. `cancel(repo, job)` targets only this caller’s pending job. `release(repo)` removes only its own grant.

### Live access changes

A client plugin can use `github_client_api::api::Proxy(psibase_client_plugin::Streaming::new("github")).access_revision()` to watch its own grants. The stream emits an initial revision and a new one when this caller’s grants change. It omits other apps’ permissions, credentials and repository contents. Recheck the effective scope through `status` before showing cached results. An event never authorizes a request.

GitHub’s own view uses a prepared LiveQuery over its local connections. Grant changes update the page without GitHub API calls. Branches, files and remote history are fetched through the plugin when opened or refreshed. Choose **Refresh** after a push from another device.

### Repository discovery

Request `authorize("*", false)` for read access across the connected repositories. After approval, call `execute` with that grant, `"*"` and the operation `{"op":"repositories","page":1}`. Use a concrete repository for file, history and branch operations. Use the exact repository name in the initial request when you need only one.

### Operations

The [decoder](client-plugin/src/operation.rs) rejects unknown operations and fields. Each operation carries an `op` string, for example `{"op":"branches","page":1}`. Object identifiers are 40 lowercase hexadecimal digits. Pages start at 1.

| Operation | Additional fields |
| --- | --- |
| `repositories` | `page` (all-repositories grant) |
| `repository` | None |
| `branches` | `page` (100 per page) |
| `branch`, `ref` | `branch` |
| `history` | `sha`, `page` (30 per page) |
| `compare` | `base`, `head` |
| `commit`, `blob` | `sha` |
| `tree` | `sha`, `recursive` |
| `putBlob` | Base64 `content` |
| `putTree` | `tree` entries with path, type, mode and SHA. Optional `base_tree` for changes |
| `putCommit` | `tree`, `parents`, `message` and optional `author`, `committer`, `signature` |
| `createBranch`, `advanceBranch` | `branch`, `sha` |

The last five operations require push access. Branch updates always set `force` to false. GitHub may reject signatures or generate a different ID from a commit submitted via REST. Verify every returned object ID against the original Git bytes before any branch change. See [PsiDE sync](../PsiDE/ide/GITHUB.md) and its [typed adapter](../PsiDE/ide/github-vault.mjs). Repository access covers all branches. Fetch permits copying private history. Pushes may trigger workflows.

## Terminal

Run `clpsi github` to inspect saved connections or `clpsi github help` to list commands. The terminal reads this client’s signed-in account catalog. Browser connections do not automatically transfer to the terminal.

```sh
clpsi github connections
```

On a host with Vault-backed HTTP, the plugin also provides read-only access to repository metadata, branches, Git objects and UTF-8 files. For example, `clpsi github read OWNER/REPO README.md --branch main` resolves the Git tree and checks the file’s Git blob ID before rendering it. It accepts regular files up to 1 MiB and rejects symlinks, truncated trees and invalid paths. Omit `--branch` for the default branch. Use `clpsi github connect OWNER/REPO` for one repository. Both `connect` and `disconnect` require an explicit repository or the word `all` for the account connection. Only Vault receives the token.

## Limits and deployment

- Install and list the GitHub app before using the connection button in PsiDE. A plugin alone cannot open the GitHub permission page. The user must have both applications installed in the same Home network. On a network without this listing, Home reports that GitHub is unavailable.
- Vault-backed GitHub grants work in an authenticated, personal Home session. The generic terminal lacks Vault-backed HTTP today. Setup, disconnection and remote reads need that capability. Use GitHub in Home for these operations. Local Git storage and Git signing belong to the separate Git app.
- This connector targets the GitHub.com REST Git data API. It does not implement Git smart HTTP, force pushes, branch deletion, issues or pull requests. Existing organization approvals, protected branches, workflow restrictions, provider rate limits and Vault budgets still apply.
- Supervisor limits HTTP bodies and replies to 12 MiB. PsiDE applies additional history, file and object limits. REST can omit historical commit bytes, so some imported objects remain GitHub-only references. An exact signed commit can also fail to round-trip. In that case PsiDE aborts before moving the branch. Already uploaded objects may remain on GitHub.
- App permissions persist across sessions on this device. The browser page must stay open until the Vault setup result has been recorded. If interrupted, reconnect in the GitHub app. Revoking access cannot stop a GitHub request that already left the browser.

## Build and test

Open this release in PsiDE and choose Verify for an independent rebuild. For terminal builds use the standalone PsiDK tool and the SDK selected by `pside.lock` from the root of the extracted source.

```sh
psidk build . --sdk /path/to/sdk --clean --out ../release
psidk verify ../release --sdk /path/to/sdk
```

### Platform maintainer tests

From the user package workspace with the matching Psibase toolchain, run the following commands.

```sh
cargo test --locked --target "$(rustc -vV | awk '/^host:/{print $2}')" -p github-client-plugin -p github-cli-view
cargo build --locked --release --target wasm32-wasip1 -p github-client-plugin -p github-cli-view -p pside-client-plugin
node Github/assemble.mjs "$CARGO_TARGET_DIR/wasm32-wasip1/release/github_client_plugin.wasm" /path/to/empty-release
node --test PsiDE/ide/test/github*.test.mjs
node Github/test/browser.mjs
node PsiDE/ide/test/github-vault-browser.mjs
```

The assembler reads `github_cli_view.wasm` beside the plugin and installs it at `cli/cli.wasm`. Use the workspace target path when `CARGO_TARGET_DIR` is unset. Browser tests use Playwright Core with Chromium and WebKit. The installed [Home test](../Ai/test/home.mjs) accepts `--github` on a disposable test network with AI, GitHub and PsiDE installed. It intercepts provider requests with generated test values.

### SDK release catalog

The historical SDK remains unchanged unless a maintainer explicitly sets `PSIDE_GIT_CLIENTS`. In a separate SDK preparation copy, use a JSON manifest containing exactly the inputs `base`, `git`, `github` and `pside`. Each entry supplies `file` (relative to that manifest or absolute) and an independently reviewed `sha256`. The three plugin entries also supply their release `version`. Use the original pinned `sdk/client-api.json` as the base and the actual release Wasm files as plugin inputs. Keep the base in a separate file from the output.

```sh
cd PsiDE/ide
export PSIDE_GIT_CLIENTS=/path/to/reviewed-inputs.json
node prepare-client-api.mjs /path/to/psibase
node --test test/client-api.test.mjs
```

This updates the generated client reference in the preparation copy. Regenerate and pin the SDK release using its [maintenance procedure](../PsiDE/ide/SOURCE.md) before distribution.
