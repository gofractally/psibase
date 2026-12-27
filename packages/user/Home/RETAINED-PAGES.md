# Running an app while Home is open

A plugin with background access can exchange data through Supervisor. Some
features also need an app's page to stay active, for example to verify a
live feed. Ask separately for that access when the user enables the feature.
Explain what will run and why, including any battery or data usage.

Home remembers the decision per network and signed-in account on this device
in the typed privacy record in IndexedDB. Once Supervisor confirms the account
and the store confirms installation, Home can load the app's root page in its
usual sandboxed frame. Returning to the app brings this same page forward.
On a hidden page, check `dock.visible()` and pause work the user didn't request.
This permission grants no extra access to transactions, the microphone or the
camera. The browser may suspend work, and closing Home ends the session.

## Requesting and releasing access

Use the existing Home message channel. Send to the exact trusted Home origin.
Check the origin and require `event.source === window.parent` before accepting
a reply. Home identifies the app from its own frame registry. Use a fresh
positive integer request ID for each call.

```ts
window.parent.postMessage({
    dock: 1,
    type: "background-access",
    id,
    op: "request",
    retain: true,
    reason: "Check for mentions in the conversations you follow.",
}, homeOrigin);
```

| Operation | Behavior |
|---|---|
| `request` with `retain: true` | A visible page can ask to run while Home is open. Provide a plain explanation of 1–160 characters. An existing plugin grant needs a new prompt. |
| `status` | Read the current decision without prompting. |
| `settings` | From the foreground, open the user's app settings. A refusal can only be changed there. |
| `release` | Give up page retention. Save the user's choice before sending this request. Home can remove a hidden frame before the reply arrives. Plugin access survives. |
| `mention` with `account` | After verifying a mention, pass only the author's account name, without an @ prefix. |

Home replies with `dock: 1`, `type: "background-access-reply"`, the request
`id`, `status` and `retained`. It also sends updates under ID zero. Run the
background feature only while `status === "allowed" && retained === true`.
Treat `"denied"`, `"ask"`, `"unavailable"` and missing fields as no page grant.
A user can turn off page retention or background access in **Settings → Apps**.
Home removes the hidden frame on revocation. A foreground app receives an update
and keeps its frame until it leaves the foreground. Closing a frame from the
open-apps panel prevents a reconnect from reopening it during this session.

Home displays a mention only for a hidden, retained app when the author's
contact or individual permissions allow both messages and notifications.
Do Not Disturb, blocks and per-app notification settings take precedence.
Home uses fixed wording and the app's name, and limits notices per app to
one every three seconds. It never reports whether it displayed a notice.
The app is responsible for authenticating authors and checking local mute rules.

## Checking a browser

From `packages/user/Home/ui`, use Node 22.18+ with esbuild and playwright-core
available. If the driver is in a separate installation, set `PLAYWRIGHT_CORE`
to the folder containing its `node_modules`.

```sh
node e2e/peer-retention.mts chromium
node e2e/peer-retention.mts webkit
```

These checks isolate the real permission, privacy, storage, dialog and page
lifecycle code in a browser with a cross-origin test app. The account,
installed app list and contacts are fixtures. They need no chain or live peers.
