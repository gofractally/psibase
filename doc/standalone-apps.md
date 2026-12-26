# Working on Chat, Forum and Mail

The source of truth is the standalone repository, including its services,
client plugin, terminal view, UI, tests, assets and listing. Open that
repository in PsiDE to work on one app. Platform integration uses the same files.

| App | Canonical repository | Checkout in Psibase |
| --- | --- | --- |
| Chat | [gofractally/chat](https://github.com/gofractally/chat) | `packages/user/Chat/app` |
| Forum | [gofractally/forum](https://github.com/gofractally/forum) | `packages/user/Forum/app` |
| Mail | [gofractally/mail](https://github.com/gofractally/mail) | `packages/user/Mail/app` |

## Fetch only what you need

A regular Psibase clone records each app's exact Git commit. A recursive
clone also checks out the sources. For an existing clone, run these commands
from the Psibase root as needed.

```sh
tools/fetch-apps.py mail    # just Mail
tools/fetch-apps.py         # all three, before using the shared Cargo workspace
tools/fetch-apps.py --check # offline pin and layout check for a clean build
```

The helper initializes missing submodules from GitHub. It leaves existing
branches, edits and commits alone. CMake initializes missing apps because the
shared workspace needs all three. Use `-DPSIBASE_FETCH_APPS=OFF` to disable
that step. The normal full build still needs the other Psibase dependencies.
Once initialized, the app checkouts work offline. Use a filesystem and Git
checkout with symbolic links enabled. A GitHub source archive alone omits
submodules.

After a Psibase update, review any local app changes with `git status` in
each checkout. Save or commit your work first. To explicitly switch a clean
checkout to the newly recorded revision, run e.g.
`git submodule update --init --checkout -- packages/user/Mail/app`.

## Change an app

Submodules start at a detached commit. Create a branch inside the app before
editing. For example, to propose a Mail change starting at the platform pin, use the following commands.

```sh
cd packages/user/Mail/app
git switch -c my-mail-fix
# Edit and test here, then inspect and stage the intended files.
git status
git add -p
git commit -m "Fix Mail delivery"
git push -u origin my-mail-fix
```

Review and merge the app change in its own repository. If the merge assigns a
new commit, use that final commit for the platform. To pick up a published
revision from the Psibase root with a clean Mail checkout, set `PUBLISHED_COMMIT` to the reviewed SHA and run the following.

```sh
app=packages/user/Mail/app
git -C "$app" fetch origin
git -C "$app" switch --detach "$PUBLISHED_COMMIT"
git add "$app"
tools/fetch-apps.py --check
git diff --cached --submodule=log
```

Run the integration tests and commit the pin in Psibase. Keep review commits
reachable on GitHub until their replacement pins have landed. Never use
`git submodule update --remote` for reproducible builds.

## What lives in Psibase

The parent tracks a Git link per app, relative symlinks at the existing package
paths, Cargo workspace manifests, package shims and Yarn/Vite/Vitest configuration.
For example, edits through `packages/user/Mail/client-plugin/src` change the
Mail checkout. Git in Psibase sees a dirty submodule and can stage only a
commit ID for it. Use `git -C packages/user/Mail/app diff` to see the edits.

The builder initializes the recorded commits and runs `tools/fetch-apps.py --check`
before packaging. It fails on missing or mismatched checkouts, dirty app trees,
broken or escaping links and tracked files outside the workspace adapter list.
A new test, document or source file belongs in the app repository.
