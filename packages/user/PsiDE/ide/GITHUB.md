# GitHub in PsiDE

Open PsiDE in Home. Click **GitHub** in the footer to browse a linked project. **Git → GitHub** opens the connection and sync form. Requests go from the editor to `api.github.com`. No GitHub credentials or repository contents pass through the PsiDE model companion, an App Store service or a Git proxy during synchronization.

## Browse branches and revisions

1. In an unlinked project, enter a GitHub URL or `owner/repository` and choose **Browse history**. A private repository needs a read token or a saved Vault credential. To try a public example, enter `octocat/Hello-World`.
2. Choose a branch at the left. Filter loaded names by typing in **Filter branches**. The list identifies the default branch, protected branches and your linked branch. Use **Load more branches** for additional pages.
3. Follow the colored parent lines. A ring indicates a merge. Branch labels identify the heads of loaded branches. **Compare with…** adds a second branch to the same graph. Shared commits appear once. This compares ancestry, with no merge or file changes. A branch may be entirely contained in the other.
4. Select a commit to read its author, date and message. Follow a parent to jump to its row, copy the full SHA or open the GitHub commit page for file changes. **Load older commits** retrieves the next available page for each displayed history. Off-page parents become clickable once loaded. **Refresh** rereads heads and starts at the newest page. Extremely wide histories use the parent list in place of the graph.
5. **Branch here…** creates a local branch at that exact revision and downloads its ancestry. **Open snapshot** in the history view imports the selected commit into a separate, unlinked browser workspace. The initial local commit records the original SHA. The source must include a valid `pside.json` at the root. The original workspace and its GitHub destination stay intact.

## Work locally with branches

Select **Git** or the branch name in the footer. A new project starts on `main` after its first commit. Use **Working changes** to review each changed file. **Diff** beside a revision compares it with its first parent, including hidden files and executable modes. For an initial commit the comparison starts with an empty tree.

- **New branch…** lets you choose any stored commit. **Branch…** beside a revision preselects it. A new branch at the current tip carries your working edits. Switching to a different revision requires a clean checkout. **Restore** replaces working files without moving the branch.
- **Current branch** switches the checkout. Choose another local or fetched branch under **Compare with** to see the ahead and behind counts. **Compare files** shows the changes between the two tips.
- **Merge…** moves forward when possible. Otherwise it combines both sides since their common ancestor and records both parents. For overlapping changes, select a side, keep a deletion, or edit the result. You can inspect the common base. Binary or large files require a side selection.
- **Rebase…** replays local commits onto the selected tip. PsiDE creates a local `pside-backup-…` branch before rewriting commits. Choose it under **Current branch** to recover the original work. A fast-forward rewrites nothing. Replaying merge commits, combining unrelated histories and resolving multiple best merge bases require another approach. You can merge a branch containing merge commits.
- Before accepting, review the destination and resulting ID. Cancel at any conflict or at the final confirmation to leave files, branches and history unchanged. The operation is saved in one transaction in this browser. No GitHub request is involved.
- **Git bundle** exports all local branches and their ancestors, including historical files that have been deleted. Create a local branch at any additional remote tip you want in the bundle. Store a backup outside browser storage. A folder import reads working files only.

## Fetch and push full history

1. Open **Git → GitHub**. Enter the repository URL or `owner/repository` and an existing branch, or leave the branch blank for the default. Use **Open with full history** to start a project with the selected branch, its commits and every merge parent. From an existing Git project this opens a separate project.
2. To update the current project, choose **Fetch full history**, or select the branch in **Browse history** and fetch that branch. The remote tip appears under **Compare with**. Fetch leaves your working files and local branches in place. Select the remote tip and merge or rebase when ready. Fetch each additional branch you need.
3. To publish, commit your changes, choose **Push / fetch**, review the repository and fill in the destination beneath **Push**. **Push branch…** asks for confirmation. A new name creates a branch. For an existing branch, first fetch its history and make sure that tip is an ancestor of your work. GitHub must already have an initialized repository.
4. Before uploading, review historical content, including dotfiles, credentials and removed files. Automatic screening catches some common secrets. A push includes all reachable unpublished commits, their parent links, trees and blobs. PsiDE checks object IDs, rereads the destination, and requests only a [fast-forward update](https://docs.github.com/en/rest/git/refs#update-a-reference). If the branch has changed, fetch and integrate it. Publish rebased work under a new name if it would replace shared history. An interrupted push may have uploaded objects, so fetch again before retrying.

History browsing uses pages of up to 100 branches and 30 commits, pinned to a selected tip. **Refresh** starts a new view. Closing Git discards the graph in memory. Deliberately fetched commits and tracking references remain in IndexedDB. When offline, use **This browser** to work with the stored revisions.

GitHub can omit original Git metadata, such as the time zone in an unsigned commit. In that case PsiDE retains the original ID, parents, metadata and file tree. It verifies the original commit exists on the destination before publishing descendants. It cannot export a native bundle containing that commit or copy it to a destination that lacks it. A push stops before moving the branch if GitHub produces a different object ID.

Full transfer supports up to 512 reachable commits, 12,000 objects, 96 MiB and 4,500 requests per operation. File limits include 500 visible files, 8 MiB per file, 32 MiB per checkout, 4,096 tree entries and 12 path levels. Symlinks, submodules, special file types and truncated trees stop the transfer. API rate limits may be smaller. A failed fetch never installs partial history.

## Optional snapshot sync

Use this mode to copy files between projects that do not share Git history. **Sync & access** returns to the connection controls. **Use for sync** fills in the selected branch. Snapshot links belong to one local branch. Unlink to change the snapshot destination. Each snapshot push creates a single new remote commit, with its parent at the reviewed remote head. Local intermediate commits remain in this browser. Snapshot sync skips dotfiles and preserves unmanaged remote files.

### Import a snapshot

1. Paste a GitHub repository URL or enter `owner/repository`. Leave Branch empty to use the default. Use a repository with at least one commit.
2. Click **Fetch snapshot**. Public reads can work without a token. Fetch shows the branch head and proposed changes. The list describes what a push would do to GitHub.
3. For a repository with `pside.json` at the root, choose **Open as new project**. This creates a separate browser workspace with a local commit recording the fetched revision. Inspect source before running a build. Editing, local Git and cached SDK features remain usable offline. Network synchronization needs a connection.

### Link an existing project and push a snapshot

1. Save a local commit under **Git**. Choose the **GitHub** tab. Fetch the destination and review its owner, branch, head and paths. A new repository can start with a README.
2. Choose **Link this project**. Confirm the connection. Linking sends no files.
3. Review additions, replacements and any proposed deletions. Paths marked **Keep** remain in the destination. Give the change a commit message. If you have no saved token, enter one in the GitHub tab. Choose **Push one snapshot** and confirm. Pushing to a public repository makes the changes public.
4. For later changes, commit locally and fetch again. A changed remote head blocks an outdated push. A clean linked project can update after a compatible remote advance. When histories diverge, open the fetched state in a separate project. Compare and reconcile before sending anything.

## Authorize GitHub

Signing in to github.com gives GitHub its own browser session. PsiDE uses a [separate API credential](https://docs.github.com/en/rest/authentication/authenticating-to-the-rest-api). GitHub [allows cross-origin API requests](https://docs.github.com/en/rest/using-the-rest-api/using-cors-and-jsonp-to-make-cross-origin-requests).

[Create a short-lived fine-grained token](https://github.com/settings/personal-access-tokens/new?name=PsiDE&expires_in=7&contents=write). Choose the resource owner and **Only select repositories**. Select only this repository. Under repository permissions grant **Contents** read access for private fetches or read and write for pushes. Organization approval or branch rules may still apply. Use a dedicated development branch when appropriate.

### Remember a token with Vault

Open **Connect your own GitHub repository** below the token field. The link opens GitHub with the resource owner, proposed token name, seven-day expiry and Contents write permission filled in. GitHub still requires you to select the repository and confirm. For private read access, change Contents to read-only.

Enter the token in the **Fine-grained token** field and leave **Use Vault** checked for your own signed-in Home account. Choose **Fetch snapshot**. After success, look for **Saved on this device**. Subsequent requests reuse it after you reload. The password field stays empty. Enter a replacement to rotate the token. If a credential expires or is revoked, create a new one. Turn off **Use Vault** to use a temporary credential or make an anonymous public read.

Vault seals the token for this network, account, PsiDE and repository. Only the sealed bytes persist in a separate IndexedDB database in this browser profile. No cloud sync is assumed. The editor asks Vault to open the token when a request needs it. Vault retains its encryption key. An active PsiDE release can use the credential while the account is unlocked, so trust that release and use a minimally scoped token. The assistant, project files, Git history, exports and App Store listing have no access through this field.

**Forget token** deletes this repository’s saved copy on this device. Unlinking a project and revoking a credential are separate operations. To invalidate the token everywhere, [revoke it on GitHub](https://github.com/settings/personal-access-tokens). If Vault is locked, unlock it in Home. When Vault is unavailable, temporary entries clear on dialog close. The standalone HTML and a plain local web server lack a Home Vault session.

## Local review and build records

A locked build record binds the exact complete Git tree to its build inputs. Hidden paths such as `.github/` and executable bits are preserved by Git but excluded or normalized by the project builder. If the trees differ, the editor leaves **Build record** unavailable and omits a Git identity on deployment. The release’s independent source snapshot remains available for verification.

Snapshot links are stored per local branch. When a snapshot is linked, choose **Use full history** to access a separate repository and push destination without deleting the snapshot link. **Return to snapshot link** resumes snapshot transfers.
