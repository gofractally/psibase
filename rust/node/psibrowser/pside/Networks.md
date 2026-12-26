# Choosing a network on Mac

Open PsiDE and choose a network. The choice happens before any local node, development listener or local test identity starts.

| Mode | What opens | Who supplies the apps |
|---|---|---|
| Local development | The desktop editor and a private node on this Mac | The signed bundle and projects installed in this workspace |
| Hosted network | The selected provider’s Home in WebKit | The HTTPS provider. It is trusted to serve the correct chain, app code and data. |

For Hosted, enter the network domain or its Home URL. For example, `https://home.tix31.localhost:9657/` opens a network already running on this Mac. Other networks need working HTTPS for their app subdomains. API-only endpoints, plain HTTP, credentials in URLs, paths and the private development domain are rejected.

Choose **Use this choice at startup** to skip the picker next time. **PsiDE → Change Network…** (⌘,) restarts the app on another network. Local development uses its normal editor shutdown and node stop. Each hosted HTTPS domain and port has a distinct WebKit website store and a separate namespace for Vault passkeys. Changing the endpoint changes that identity. Local development keeps a separate workspace. The last eight addresses are remembered on this Mac.

**Hosted trusts that provider.** Use only networks you trust with your account. Hosted performs no header, package or state verification. Someone who takes over the domain could supply different software at the same address. There is no automatic fallback to local development when TLS or a remote load fails.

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
