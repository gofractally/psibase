# Standalone apps

App code, tests, assets and listings belong to the app repository. PsiDE can
clone and test it directly. Psibase records the revision to use with its
native workspaces. Each checkout has its own Git history and remote.

| Repository | Checkout in Psibase | Native workspace |
| --- | --- | --- |
| [gofractally/accounts](https://github.com/gofractally/accounts) | `packages/system/Accounts/app` | yes |
| [gofractally/appstore](https://github.com/gofractally/appstore) | `packages/user/AppStore/app` | yes |
| [gofractally/bitcoin](https://github.com/gofractally/bitcoin) | `apps/bitcoin/app` | yes |
| [gofractally/bridge](https://github.com/gofractally/bridge) | `packages/user/Bridge/app` | yes |
| [gofractally/btc-relay](https://github.com/gofractally/btc-relay) | `apps/btc-relay/app` | yes |
| [gofractally/chat](https://github.com/gofractally/chat) | `packages/user/Chat/app` | yes |
| [gofractally/contacts](https://github.com/gofractally/contacts) | `packages/user/Contacts/app` | yes |
| [gofractally/eth-relay](https://github.com/gofractally/eth-relay) | `apps/eth-relay/app` | yes |
| [gofractally/ethereum](https://github.com/gofractally/ethereum) | `apps/ethereum/app` | yes |
| [gofractally/exchange](https://github.com/gofractally/exchange) | `packages/user/Ex/app` | yes |
| [gofractally/favor](https://github.com/gofractally/favor) | `packages/user/Favor/app` | yes |
| [gofractally/forum](https://github.com/gofractally/forum) | `packages/user/Forum/app` | yes |
| [gofractally/git](https://github.com/gofractally/git) | `standalone/git` | optional |
| [gofractally/github](https://github.com/gofractally/github) | `standalone/github` | optional |
| [gofractally/ipfs](https://github.com/gofractally/ipfs) | `packages/user/Ipfs/app` | yes |
| [gofractally/mail](https://github.com/gofractally/mail) | `packages/user/Mail/app` | yes |
| [gofractally/powerplay](https://github.com/gofractally/powerplay) | `packages/user/PowerPlay/app` | yes |
| [gofractally/profiles](https://github.com/gofractally/profiles) | `packages/user/Profiles/app` | yes |
| [gofractally/psi](https://github.com/gofractally/psi) | `packages/user/Psi/app` | yes |
| [gofractally/pside](https://github.com/gofractally/pside) | `standalone/pside` | optional |
| [gofractally/relay](https://github.com/gofractally/relay) | `packages/user/Relay/app` | yes |
| [gofractally/teams](https://github.com/gofractally/teams) | `packages/user/Teams/app` | yes |
| [gofractally/tickets](https://github.com/gofractally/tickets) | `standalone/tickets` | optional |
| [gofractally/tokens](https://github.com/gofractally/tokens) | `packages/user/Tokens/app` | yes |

## Fetch only what you need

A regular Psibase clone records each app's exact Git commit. A recursive
clone also checks out the sources. For an existing clone, run these commands
from the Psibase root as needed.

```sh
tools/fetch-apps.py mail    # just Mail
tools/fetch-apps.py --workspace  # native workspace sources only
tools/fetch-apps.py              # include the optional projects too
tools/fetch-apps.py --check # offline pin and layout check for a clean build
```

The helper initializes missing submodules from GitHub. It leaves existing
branches, edits and commits alone. CMake initializes missing native workspace checkouts. The four optional
projects have no legacy package paths in this tree. Use `-DPSIBASE_FETCH_APPS=OFF` to disable
that step and require those checkouts to exist. The normal full build still needs the other Psibase dependencies.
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

## Native packages and standalone targets

Psibase keeps Cargo and CMake integration, workspace locks, build tools and
test runner configuration. Directory links share whole source trees where
possible. File links allow both layouts to use the same code even when their
paths differ. Generated files and build products stay out of Git. Run native
tests from the original workspace paths so their shared dependencies resolve.
For example, `tools/check-app bitcoin` also initializes its relay.

Some native packages use an ABI or account name different from the public
PsiDE example. Their native-only sources and integration tests are kept in
the app repository, often under `platform/`. Teams uses `teams` in Psibase
and `teamlab` for the example. The native Relay enables the deployment root
field. PowerPlay, Accounts and App Store also need target-specific code.
Some TypeScript test inputs have an additional `.in` suffix in the repository
to keep native imports out of the standalone compiler. The workspace presents
them with their usual names. Changes affecting both targets need both suites.

When adding a file inside a linked directory, commit it in the app. When the
workspace exposes individual files, also add a relative link under the original
package path. Re-run the offline check after staging the new pin and links.
Changes to the pin do not carry uncommitted files from a developer's machine.
