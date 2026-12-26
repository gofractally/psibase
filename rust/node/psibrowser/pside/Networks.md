# Choosing a network on Mac

Open PsiDE and choose a network. The choice happens before any local node, development listener or local test identity starts.

| Mode | What opens | Who supplies the apps |
|---|---|---|
| Local development | The desktop editor and a private node on this Mac | The signed bundle and projects installed in this workspace |
| Verified hosted network | The selected network’s Home through a private WebKit origin | PsiDE verifies deployments using the installed producer enrollment or an operator checkpoint with a trusted observer. |

For Hosted, enter the network domain or its Home URL. For example, `https://home.tix31.localhost:9657/` opens a network already running on this Mac. Each hosted network needs HTTPS for its app subdomains, an installed trust profile and a reachable proof source. API-only endpoints, plain HTTP, credentials in URLs, paths and the private development domain are rejected.

Choose **Use this choice at startup** to skip the picker next time. **PsiDE → Change Network…** (⌘,) restarts the app on another network. Local development uses its normal editor shutdown and node stop. Each hosted HTTPS domain and port has a distinct WebKit website store and a separate namespace for Vault passkeys. Changing the endpoint changes that identity. Local development keeps a separate workspace. The last eight addresses are remembered on this Mac.

## App updates

On the first verified connection, compare the four release fingerprints with a copy you trust. The Mac asks for one decision before opening the protected browser profile. Future changes to Home, Supervisor, Vault and Common API always require approval. Choosing **Not Now** leaves the profile locked. Press ⌘R to retry. Restoring the approved deployment also permits access.

Other apps start pinned at their first verified release. Use **Network → App Updates…** (⌘U) to pin a deployed app by account name, such as `tokens`, before opening it. Choose an existing app to change its setting. When a new version is first requested, review the previous and new fingerprints. **Enable automatic updates for this app** is optional, specific to the selected account on this network, and unavailable for protected apps. An active release change still pauses the window. Reopen Home to avoid mixing code from different versions. An automatic update is applied when the app next loads.

An approval grants the selected version access to that app's existing permissions and storage. It does not sign a transaction, ask for a passkey, clear active keys or revoke saved grants. This is a local decision. A valid deployment proof alone cannot tell you whether the code is safe.

## What the verification indicator covers

PsiDE checks deployed files before handing them to WebKit. The operator installs one of two trust profiles.

**Signed network** — On an enrolled single-producer network, PsiDE checks the signed deployment root and requests each app’s proof as needed. No separate observer is required. A signed WebSocket feed verifies changes while you work. If an active deployment changes, select **Reopen Home** to verify the current release and review any changes. The client remembers the highest verified block and refuses older blocks. It reconnects after 8 seconds without an update. A server can delay an unseen release within the 15-second clock window. The signer must be dedicated to this chain.

**Legacy network** — The installer supplies the chain ID and deployment receipts. The observer supplies current deployment information independently of the website. A historical Merkle proof alone cannot establish that an app is still current. If the observer is unreachable, a deployment changes, or a proof or file fails its check, the requested files stay blocked. Ask the network operator for an updated checkpoint after a release. Use ⌘, to change networks.

The title bar shows the network. Pages see an isolated name ending in `.pside.test`. Signed networks isolate browser storage by enrollment. Legacy networks isolate it by deployment set. Save local projects before switching. This preview has no automatic migration of browser storage between deployment sets. Hosted requires connectivity and disables service workers. Local development is independent.

Legacy mode trusts the operator and observer. A network with unsigned blocks such as the tix31 test chain cannot prove finality from producer signatures. The Mac can check the website against the operator's socket, but a compromise of the whole operator invalidates that freshness assumption. Live API data, user content and transaction execution still require their own security checks. See [verification and deployment operations](verified/README.md).

## Local AI

In local development select **AI → Connect AI** in a project. When Home opens, choose a provider in AI. For Apple Intelligence, choose **Set up Apple Intelligence → Check availability**, select the model and add it. Review the sharing selection and return to PsiDE. Adding a model alone does not share it. Apple Intelligence needs an eligible Mac with Apple Intelligence enabled and macOS 26 or later. This model supports focused chat. Choose a model with tool support for autonomous development.

Hosted starts with the native AI channel disabled. Only select **Allow this network to request local AI** for a trusted network. A native sheet asks before the first Apple generation or access to each local model server in that window. The app opens no AI listener. The connection does not automatically load local model weights. For an existing compatible server, keep network sharing and browser CORS disabled. Enter its actual loopback address in AI.

Hosted uses the network’s own versions of Supervisor, AI and PsiDE. Full integration needs a compatible release on that network. Older versions using Supervisor’s Apple extension message format can reach the native Apple channel. Versions lacking AI, model sharing or Connect AI will not gain those features by opening in the Mac app.

## Command line

Run the executable inside the bundle with one of these options. The first two override the saved mode for this launch only. Native hosted AI is disabled for a direct command-line address.

```sh
"$APP/Contents/MacOS/PsiDE" --network https://home.mynetwork.tld:8443/
"$APP/Contents/MacOS/PsiDE" --local
"$APP/Contents/MacOS/PsiDE" --choose-network
```

Use an absolute `PSIDE_DATA_DIR` for a separate test profile. The preview has its own bundle identifier and data directory. It is a locally signed development build. Use disposable accounts. The local development network is a test producer. PsiBrowser’s existing `--light` still executes blocks, and node delta sync imports state from a trusted checkpoint. Neither runs in Hosted.
