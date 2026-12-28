# Git

The Git app manages repositories for one account, on one network, on one device. The browser and terminal load the same client plugin. Each has its own storage. Use a bundle or a Git remote to move work between devices. The only on-chain state is a public signing-key directory.

## In the installed Home app

Open Git once while connected. Under **My account** you see both **My projects** and **Created by apps**. Create a repository and choose **Save version** to add or replace files by name. Open a version to compare changes. **Restore this version** creates a new commit so the later work is still in the history.

Use **Apps** to allow an app to create repositories under its own name. For example, PsiDE can create `pside/tickets` and update it. Only you can create the plain repository `tickets`. The two are separate. Use **App access** on a repository to change who can read or write it. To cut off an app completely, stop creation and revoke its access on each existing repository. Apps can keep previous copies.

After **Ready for offline use**, choose **Keep offline** for a branch. This copies its history to Git's IndexedDB. Anyone using this browser profile can open the copy without signing in. In airplane mode launch Home and choose Git. You can also make a new project, save versions, branch, compare, restore and download a bundle. Offline work is unsigned. Home provides no account authority in this mode. The local store is subject to browser eviction. Use **Download backup** for an independent copy.

When connected, open **Offline copies** and select **Copy to my account** to fast-forward the same branch. If both copies changed, make a new branch first. Offline copies stay separate until copied in either direction. **Remove offline copy** clears just that offline repository and all its branches.

The account view uses Supervisor's persistent tables in IndexedDB, scoped to this network, user and Git. Neither app grants nor ordinary Git saves require transactions. Selecting **Register on chain** or revoking that registration is optional and public.

## Sign a commit in Home

1. Open **Git** and choose **Signing keys**. **Copy key** copies an OpenSSH public key. **Register on chain** records your account's endorsement in an account transaction. It is optional for local signing and GitHub.
2. On [GitHub's new key page](https://github.com/settings/ssh/new), enter a title, select **Signing Key**, paste the public key and click **Add SSH key**. Confirm your identity if GitHub asks. Use an email associated with that account, including its GitHub no-reply address if preferred.
3. Create a repository in Git. Choose **App access**, enter `pside`, select **Write** and grant access. This includes older versions of deleted files.
4. In PsiDE, open **Git → This browser → Account repositories & signing**. Refresh, select the repository and enable **Sign with Vault**. Enter an author such as `Alex <alex@example.org>`, add a message and commit. Check the exact Git object in Vault. Declining cancels the commit.
5. **Save branch to Git** copies only that branch's reachable history. **Fetch branch** writes a tracking branch. **Open as project** creates a separate workspace from a branch containing `pside.json`. Git's own history view verifies P-256 SSH signatures locally and can check a key against an expected account on the network.

GitHub account association, repository push permission and the chain's signing-key directory are independent. The [GitHub connector](../Github/README.md) uses a separate credential. If the GitHub REST API cannot preserve exact commit bytes, export a bundle and push through ordinary Git. Do not re-create a signed commit to work around an ID mismatch.

## Terminal

Run `clpsi git` to browse the current account’s local repositories. Select a repository with the arrow keys and press Enter for branch tips and history. Press **r** to refresh, **Esc** to return or **q** to close. The Git account supplies both the terminal view and the client plugin. These commands use the terminal’s account store, independently of GitHub.

```sh
clpsi git help
clpsi git repositories
clpsi git create tickets
clpsi git save tickets tickets.bundle
clpsi git history tickets
clpsi git fetch tickets -o tickets-copy.bundle
clpsi git grant tickets pside read
clpsi git grant tickets pside none
```

**Save** imports one branch from a bundle you choose. **Fetch** exports one complete branch to the output file you choose. Both default to `main`. Add `--branch topic/1` for another branch. Create the destination repository first. Import verifies the Git pack checksum, computes object IDs, checks every reachable link and permits only fast-forwards to existing branches. New objects and the branch change commit together. The plugin never receives a working directory or runs Git. If you already use desktop Git, the following commands exchange files with it.

```sh
git bundle create tickets.bundle main
# Run the save and fetch commands above.
git bundle verify tickets-copy.bundle
git fetch tickets-copy.bundle refs/heads/main:refs/remotes/psibase/tickets/main
```

The terminal supports complete SHA-1 Git v2 bundles containing heads, ordinary and executable files, trees and commits. Delta bases must precede their deltas. Limits are 16 MiB for the input, inflated pack contents and reconstructed objects separately, 8 MiB per object and 16,384 objects. Only objects reachable from the chosen branch enter the repository. Exports retain original commit bytes and any embedded signatures. Bundle integrity checks do not establish a signer’s identity.

**Signing** requires a trusted Vault broker. `clpsi git key` and `clpsi git public-key` both use the plugin and direct you to Git in Home when the broker is unavailable. The generic terminal has no Git signing broker, checkout configuration command, SSH helper or native signature verifier. Use **Git → Signing keys** in Home for the public key, PsiDE for signing and Git’s history view for verification.

Use `clpsi --dev git=/absolute/path/to/assembled-git git repositories` for a development install. Supply the same option on each app command.

## Developer interface

The [client API](client-plugin/api/src/lib.rs) is available to other client plugins. The broker identifies the originating app. A direct plugin call from that app can only access explicitly shared repositories. The Git view alone manages grants. Read permission covers the whole repository. Write permission includes read, adding immutable objects, creating branches and advancing existing branches by fast-forward. Each signature requires a separate Vault approval. No private key, arbitrary digest signing operation or transaction authority is given to a caller.

The `repository` method takes JSON. A caller may send `{"op":"request","access":"create"}` or request `read` or `write` with an optional `name`. The pending response reveals no repository names. Open Git for the user to approve or decline. After creation is approved, `{"op":"create","name":"tickets"}` from PsiDE returns the fully qualified name `pside/tickets`. The broker supplies the app identity. A caller cannot set another app's prefix. Use the returned name for later operations. The owner can use the same JSON through `clpsi git repo`, for example `clpsi git repo '{"op":"allowCreate","app":"pside","allow":true}'`.

Use `list`, then `refs` with a repository name. Use `has` and `get` for raw objects. Upload `put` parts in order, children first. Use `advance` with the exact previous object ID or null for a new branch, plus an ancestry path. The [exchange adapter](../PsiDE/ide/git-exchange.mjs) handles validation, chunking and branch updates. The local Git object engine is exposed through [engine](engine). IndexedDB and filesystem adapters preserve original bytes and check the expected generation before moving refs.

Supported shared repositories use SHA-1 IDs, ordinary files, executable modes, directories and commit history with merge parents. Objects are limited to 8 MiB. A browser import is limited to 96 MiB and 30,000 objects. GitHub REST has separate transfer budgets. The shared Git directory currently stores heads. Locally signed annotated tags can travel through native Git. Local storage is subject to device eviction. Failed uploads may leave unreferenced objects.

## Trust and verification

The dedicated P-256 key is derived inside Vault for the account and network. Standard SSHSIG uses the Git namespace. The selected repository is contextual information and is not part of a Git commit signature. A signature does not prove who wrote the code, that the email is authentic or when the user signed. Check the expected account against the key registry. Revocation is permanent for that public key on that account. The directory retains the registration and revocation block numbers. Removing a key from GitHub is a separate operation.

## Build and test

From `packages/user` with an absolute `CARGO_TARGET_DIR` and a compatible psibase build, run the following commands.

```sh
cargo psibase -p git -p r-git build
cargo build --locked --release --target wasm32-wasip1 -p git-client-plugin -p git-cli-view -p github-client-plugin -p github-cli-view -p pside-client-plugin
WASM="$CARGO_TARGET_DIR/wasm32-wasip1/release"
node Git/assemble.mjs "$WASM/git_client_plugin.wasm" "$WASM" /path/to/new/git
node Github/assemble.mjs "$WASM/github_client_plugin.wasm" /path/to/new/github
cargo test --locked --target "$(rustc -vV | awk '/^host:/ {print $2}')" -p git-client-plugin -p git-cli-view
GIT_CLIENT_WASM="$WASM/git_client_plugin.wasm" GIT_VIEW_WASM="$WASM/git_cli_view.wasm" node --test Git/test/assemble.mjs
node Git/test/terminal.mjs /path/to/clpsi /path/to/new/git
node Git/service/test-chain.mjs
node Git/test/exchange.mjs /path/to/clpsi /path/to/new/git /path/to/pside
node Git/test/offline.mjs /path/to/new/git
node Git/test/home-offline.mjs /path/to/new/git Home/ui/dist
```

Place the prepared SDK at `PsiDE/ide/sdk` for assembly. The assembler takes `git_cli_view.wasm` beside `git_client_plugin.wasm` and publishes the terminal view at `cli/cli.wasm`. The terminal integration test uses disposable account data and native Git to create and verify fixtures. It runs clpsi with an empty PATH and checks browser and native bundle interoperability, the headless view, corrupt imports, branch advancement and account isolation.

The Git assembler writes a Files-ready folder. The manifest maps `server/service.wasm` to `git` and `server/query.wasm` to `git+1`. Each module has an adjacent `.schema.json` file. The original compiler schemas and GraphQL document remain in `schema/` for API discovery.

Release the updated Home, Supervisor and Vault together with the two apps and the PsiDE plugin. Include Vault's Git signing page, its content policy, and the updated native Vault Wasm. Git and GitHub need Home listings for normal launch and permission management. Local development tests use an isolated account and do not enroll a GitHub key. For the optional browser test pass the release directory containing both git and pside and a one-commit P-256 SSH-signed checkout on branch `vault-interop` with a README.md. See [test/browser.mjs](test/browser.mjs).
