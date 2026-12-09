# An app's page in the dock: what to build against

gofractally/psibase#2444. For the builders of app pages (wallet, bridge,
symbol, exchange). The same page must work in a frame of `home.<network>` and
at the top of its own host. Everything below is in common-lib
(`@psibase/common-lib`); an app adds no message code of its own.

Every part below is on `claude/home-dock`.

## 1. Let the dock frame your pages — there

Every page of the app, the approval page included, is served with

```
frame-ancestors 'self' home.{{root}}
```

in the app's own content policy. Nothing else may frame it. Without it the
dock shows an empty box.

## 2. Reach your plugin only through `clientPlugin()` — there

```ts
import { clientPlugin } from "@psibase/common-lib";
const plugin = clientPlugin();
await plugin.call("method", args);
```

Unchanged. In the dock the library sends the call to the dock, which carries
it to the network's one supervisor; on its own host it makes its own
supervisor frame as today. A page that calls the legacy supervisor directly
(`getSupervisor()`), or fetches with its own host's session, does not work in
the dock.

## 3. Ask the library who is signed in — there

Use `account` from common-lib for the account, sign-in, switching and sign-out.
In the dock there is ONE account for every app, the dock's; the library says
so, and `signIn`, `switchTo`, `manage`, `signOut` ask the dock instead of
leaving the page. Do not read `/common/whoami` yourself and do not keep an
account in your own storage.

Mark the chrome the dock already draws with `data-dock-hide` (your account
menu, your "home" link). It is hidden in the dock and untouched elsewhere.

## 4. Never navigate to another app — there

- A plain link to another app, or one with `target="_blank"`, needs nothing:
  the library hands it to the dock, which shows that app or opens the tab.
- `dock.open(app, path)` asks for another app by code.
- Do not build another app's address and do not call `location.assign` with
  one, framed or not.

## 5. Asking another app for something (the asking side) — there

Call your own plugin as usual; your plugin asks the other app's plugin.

**In the dock** there is nothing to handle. If the person has to decide, the
dock shows the OWNING app's approval page on top of yours, and your call is
answered when they have decided: with the result, or with the owning app's
"declined". Your page stays loaded; keep no draft for this.

**On your own host** the call fails with a refusal that names a hop:

```ts
try {
    await plugin.call("buy", args);
} catch (e) {
    const need = needsUser(e);          // { app, sentence, hop } or null; from "@psibase/common-lib"
    if (!need) throw e;
    // show need.sentence and ONE button; on the press:
    plugin.proceed(need);               // the library is told where to go, and goes
}
```

`needsUser` and `proceed` are the library's. The page does not read the id out
of the message and does not build the address. Keep the person's draft before
`proceed`; when the page loads again, ask again.

One code path serves both: in the dock `needsUser(e)` is never non-null for a
request the dock could show.

## 6. Being asked (the owning side) — there

- Serve `/approve.html?request=<id>&user=<account>`. It reads the request
  through your own plugin by its id and shows only the record.
- It must work in a frame of the dock (sections 1 to 3). Keep it small: no app
  chrome, the question, the two buttons.
- After the person decides, the page calls its plugin's decision method and
  then does nothing: it does not navigate. The plugin tells the host the
  request is decided (`host::dismiss`), and
  - in the dock, the dock takes the frame away and the asker's call goes on;
  - on its own host, the library is told where to go back to and goes.
- For the trip back on its own host the plugin says where, from its record,
  right after `host::dismiss(request)`:
  `host::dismiss_to(request, asker, back)`. `asker` is the app that asked, as
  the broker stamped it when the request was made; `back` is a path on that
  app's site (one leading `/`). The host builds the address; the plugin never
  hands over an origin. In the dock and in a terminal it does nothing.
- Until a page has moved to this, its own `location.assign` after the
  decision still works on its own host and is harmless in the dock (the
  frame is taken away).

## 7. A window of another network — there

For a page that must talk to a page of ANOTHER network, which has to run as
the person signed in THERE (the bridge's check of the other chain). Only a
window of its own gives that page a session; a frame of another site gets
none. A framed page cannot open a window, and must not hold one.

```ts
// inside the person's press:
const w = await dock.window("https://bridge.other.example/check");
w.onMessage((data) => { … });        // only what that window sent, from that origin
w.post({ … });                       // delivered to that window, at that origin only, unchanged
w.close();
await w.closed;                       // also when the person closes the window
```

- **In the dock**, the dock asks the person in its own bar ("<App> wants to
  open <host> in a new window" and Open) and opens the window on that press.
  The promise resolves then, and rejects if the person says "Not now", if the
  browser opens nothing, or if another such window is open.
- **On its own host** the library opens the window at once, so the call must
  be made inside the click handler.
- Only `https` addresses that are not this network's own; one at a time.

**What the other network's window sees, and must do:**

- It was opened by a window, so it speaks to `window.opener`.
- **It speaks first**: when it is ready it posts something to its opener
  (`window.opener.postMessage(…, "*")` is fine: it does not know the origin
  yet). Nothing sent before that is sure to arrive.
- **The first thing it is told names the asking app**:
  `{ dock: 1, type: "from", app: "<app>" }`, in answer to its first message.
  Under the dock that is the dock's own word (the dock knows the app by the
  frame it made for it), and it is the only way to tell apps apart there.
- **It checks `event.origin` on every message, and accepts exactly two origins
  of a network**: `home.<network>` (the dock: every message arrives from there,
  whichever app asked) and the asking app's own host (the app on a page of
  its own).
- It answers with `event.source.postMessage(data, event.origin)`.

The dock passes the app's messages through unchanged and reads none of them.
It never lets one app post into, or hear from, a window another app asked for.

**The opener risk, measured and accepted.** A window can reach the page that
opened it and, in some browsers, send it to another address. Under the dock
the window is opened by a small frame of the dock's own, so its opener is
that frame and not the dock's page. Measured with a window of another site
(`~/agents/app/two-chain-frames/measure-opener.mjs`):

| Browser | Can it send the dock's tab away? | Can it navigate the small frame? |
|---|---|---|
| Chromium 159 | no (SecurityError for `opener.top` and `opener.parent`) | no |
| Firefox 159 (Playwright's build) | **yes**, through `opener.top` and `opener.parent` | no |
| Safari | not measured | not measured |

Opened by the page itself (an app on its own host), the window can send that
page away in both browsers. So the frame removes the risk in Chromium and not
in Firefox. Where it remains it is accepted, for these reasons: a page that
replaced the dock is at another address, which the browser shows; a passkey is
bound to its own host and signs nothing there; and whatever the other
network's window answers is advice: what happened is read from the chain. The
dock keeps its state on the device, so when the person comes back to it, it
is as they left it.

## 8. What the dock tells and takes

All of it is automatic once the page loads the library:

| The page tells the dock | The dock tells the page |
|---|---|
| its route and title (the address bar follows) | a route to go to (Back, a link from another app) |
| its height | who the dock is signed in as |

`dock.onRoute(handler)` lets a page that moves within itself take a route
without a reload.

## Rules that do not change

- A page reaches its own app's plugin and no other.
- No page of an app holds a token or sets a session.
- Nobody but the owning app asks about its actions: the dock shows whose
  page is speaking and switches; it never draws the question.
