# Launching apps offline in Home

Open the installed Home app while connected. Sign in and open each app you want to use offline. Leave it open until it confirms that its local copy is ready. For example, Cryptopoly shows **Offline ready**. The next time Home starts without a connection, select the saved profile and tap an available app. If Home restores a saved app address, it can go straight to the app. Choose **Back to Home** to reach the launcher.

An app can supply a local practice game, editor or other disconnected experience. Each app decides which features are available and which data to keep. Connecting again leaves the local app open until you return to Home. To refresh a missing or evicted copy, open the app in Home again while connected. **Forget** removes a saved profile and its shortcuts. The app controls deletion of its local data.

## Implementing the contract

Home has no per-app list to edit. Serve the following resources on the app's own HTTPS origin.

1. Serve an independent entry page at `/__offline__/index.html`. Its content policy must permit framing by the network's Home origin.
2. Install a service worker scoped to `/__offline__/`. Cache the entry and all required local files, including fonts and runtime code. Check the version and integrity of the complete set before advertising readiness. Keep the previous working version if an update fails. Avoid caching authenticated API replies, queries or wallet material.
3. From the ordinary installed app frame, announce readiness after Home's dock greeting and the worker's successful cache check. Repeat on subsequent launches and greetings. Send the unavailable message if the app deliberately removes its local copy.
4. From the offline entry, request a profile label only if needed. Send the open message as soon as the local UI can be displayed. Home allows 20 seconds for this handshake. A missing handshake removes that profile's shortcut, leaving other apps and local data alone.

| Direction | Message type | Meaning |
| --- | --- | --- |
| Online app to Home | `psibase-offline-ready` | Local copy is usable for this profile |
| Online app to Home | `psibase-offline-unavailable` | Withdraw this shortcut |
| Offline app to Home | `psibase-offline-who` | Request the selected profile label |
| Home to offline app | `psibase-offline-user` | The `account` field holds a display name or null |
| Offline app to Home | `psibase-offline-open` | Reveal the local frame |

For an app on a standard Psibase account subdomain, derive the exact parent origin once. The following examples use the browser messaging API directly.

```js
const home = new URL(location.origin)
home.hostname = home.hostname.replace(/^[^.]+\./, "home.")
const tellHome = type => window.parent.postMessage({ type }, home.origin)

// In the online page, after the dock greeting and successful cache check.
tellHome("psibase-offline-ready")
```

An offline app that does not need a profile can send `psibase-offline-open` directly after rendering. For a profile-aware app, include the origin setup above, install the listener before asking, and keep your local state separate by profile.

```js
async function receive(event) {
    if (event.source !== window.parent || event.origin !== home.origin) return
    if (event.data?.type !== "psibase-offline-user") return
    window.removeEventListener("message", receive)
    await renderLocalWorkspace(event.data.account)
    tellHome("psibase-offline-open")
}
window.addEventListener("message", receive)
tellHome("psibase-offline-who")
```

Home derives the app identity, name and destination from the installed slot and the network address. It ignores identity, URL and permission fields in announcements. The sandboxed frame stays on the app's origin. It receives no online session, role path, wallet, peer connection or Supervisor access. A saved profile is a display choice anyone using the device may select. Protect sensitive local data separately. Tickets uses a separate passcode-protected Home flow. Previously installed PsiDE and Cryptopoly entries retain compatibility with their original messages.

## Test from source

Run `yarn test` from the Home UI directory. For a browser test, set `PLAYWRIGHT_CORE` to the directory containing the test project's package.json and installed playwright-core. Set `CHROME` or `WEBKIT` to the corresponding browser executable if your environment requires it.

```sh
yarn node e2e/offline-apps.mjs
WALK_BROWSER=webkit yarn node e2e/offline-apps.mjs
```

The test builds Home, installs two independent fixture apps on separate origins, closes the browser and stops the server. It verifies a cold start, profile selection, rejection of forged registration fields, a direct app address and preservation of local edits when the network returns.
