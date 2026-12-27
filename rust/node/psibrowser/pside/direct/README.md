# Direct installation and Files links in PsiDE for Mac

The local host accepts a boolean list on run. An omitted value means direct activation. The host still checks a fresh rebuild, ownership, the stored code, account bindings and the Files site. An existing public listing must be withdrawn before switching that account to unlisted. System starter installations keep their published metadata. A direct installation is public to anyone who can access the network.

Use the updated host modules from this directory's parent. The base Mac distribution also provides host/actions.mjs, the project library and the desktop-specific editor. This tree does not ship those generated assets. Apply desktop.patch from the root of an unsigned staging copy of the profile desktop Resources based on gofractally/pside bd33776. Check it first with git apply --check. The patch contains the native workbench, capability-gated read route, deployment panel, and the action adapter.

From a matching gofractally/pside e9ebf99 build copy the emitted developer-view.mjs, source-fork.mjs, deploy-panel.mjs, publish.mjs, deploy.mjs and pside.mjs into the staged lib/PsiDE. Keep the native versions of desk, index, host and store-read. Refresh the distribution file manifest before signing. Do not modify a signed installation. The base app uses another version of the chain host. Apply the host sources for your own node revision, keeping its network, package and enrollment checks.

In My projects choose **Fork from Files**, paste a local source link and inspect the project before choosing a different account. Imports use the host's existing private Unix socket. A source link supplies only a folder CID and fingerprint. The HTTP server checks the current workspace capability before passing a restricted Files path to readSource. The stream contains no client credentials and cannot select another node or endpoint. The editor verifies the UnixFS directory and each file, then the complete source fingerprint.

Run the host checks with the following command from the repository root.

```sh
node --test rust/node/psibrowser/pside/host/{deploy,source}.test.mjs
```
