# An app's page in the dock: what to build against

gofractally/psibase#2444. For the builders of app pages (wallet, bridge,
symbol, exchange). The same page must work in a frame of `home.<network>` and
at the top of its own host. Everything below is in common-lib
(`@psibase/common-lib`); an app adds no message code of its own.

Status of each part is marked **there** (on `claude/home-dock` now) or
**coming** (the name and shape are fixed; the code follows on that branch).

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

## 4. Never navigate to another app — there for links, coming for requests

- A plain link to another app, or one with `target="_blank"`, needs nothing:
  the library hands it to the dock, which shows that app or opens the tab.
- `dock.open(app, path)` asks for another app by code.
- Do not build another app's address and do not call `location.assign` with
  one, framed or not.

## 5. Asking another app for something (the asking side) — coming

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
    const need = needsUser(e);          // { app, sentence, hop } or null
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

## 6. Being asked (the owning side) — coming

- Serve `/approve.html?request=<id>&user=<account>`. It reads the request
  through your own plugin by its id and shows only the record.
- It must work in a frame of the dock (sections 1 to 3). Keep it small: no app
  chrome, the question, the two buttons.
- After the person decides, the page calls its plugin's decision method and
  then does nothing: it does not navigate. The plugin tells the host the
  request is decided (`host::dismiss`), and
  - in the dock, the dock takes the frame away and the asker's call goes on;
  - on its own host, the library is told where to go back to and goes.
- For the trip back on its own host the plugin says where, from its record:
  `host::dismiss_to(request, asker, back)` (coming; `back` is a path on the
  asker's site).

## 7. A window of another network — coming

For a page that must talk to a page of ANOTHER network (the bridge's check of
the other chain). A framed page cannot open a window, and must not hold one.

```ts
const w = await dock.window("https://bridge.other.example/embed");   // resolves when the person pressed Open
w.post({ … });                       // delivered to that window, at that origin only
w.onMessage((data) => { … });        // only what that window sent, from that origin
w.close();
await w.closed;
```

In the dock, the dock asks the person in its own bar ("<App> wants to open
<host>" and one button), opens the window on that press, and passes messages
both ways with the origins checked. On its own host the same call opens the
window on the page's own press (call it inside the click handler). Only
`https` addresses; one such window per app at a time.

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
