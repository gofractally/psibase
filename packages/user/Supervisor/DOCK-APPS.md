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
supervisor frame as today.

**In the dock your own host has no session for the account** (2026-12-10: the
dock's session serves every app in it, and nobody is "opened as" the account
at your host any more; Home's README, decision 2). Your page's files are
served to the dock's frame AS NOBODY, and so is everything your page fetches
from its own host: `/common/whoami` there says `null`, and a query of your
own service made with `fetch` is answered as to anybody. So what is the
account's own comes through your plugin, which the supervisor calls as the
dock's account. A page that fetches with its own host's session shows a
signed-out page in the dock (or, if the person once entered your app at its
own address as somebody else, that other account's data under the dock's
name: do not do it).

A page that still calls the legacy supervisor directly (`getSupervisor()`:
Favor) does work in the dock, in browsers that list a frame's ancestors
(Chromium, Safari): the legacy frame under your page enters your app as the
dock's account itself, before it serves the page (Supervisor
`ui/src/supervisor.ts`, `seedFromDock`). That record is the device's: your
app at its own address is then entered as that account too. In Firefox such
a page is not served in the dock at all. Move to `clientPlugin()`.

## 3. Ask the library who is signed in — there

Use `account` from common-lib for the account, sign-in, switching and sign-out.
In the dock there is ONE account for every app, the dock's; the library says
so (`account.current` is the dock's account, as the dock said it from its own
origin; your own host is not asked), and `signIn`, `switchTo`, `manage`,
`signOut` ask the dock instead of leaving the page. Do not read
`/common/whoami` yourself (in the dock it says nobody) and do not keep an
account in your own storage. There is nothing to do to be "opened as" the
account, and nothing to show for it: no "connect", no "sign in to this app".

Mark the chrome the dock already draws with `data-dock-hide` (your account
menu, your "home" link). It is hidden in the dock and untouched elsewhere.

**Draw no header of your own in the dock** (2026-12-10: "one bar"). The dock's
bar across the top is the only bar: the network, your app's icon and name, the
account. It shows only what the dock knows, and there is no way for a page to
put a title, a breadcrumb or its sections into it. So inside the dock your
page has no strip across its top: put where the person is and your sections
in the page itself (the top of a side list; on a phone the first line of the
page, and a 49 pt tab bar at the bottom of your frame with an icon over a
10 pt label, each tab at least 44 x 44 pt). At your own address keep your
header. `ownsTab()` from common-lib says which it is; a style can use
`html[data-dock]`, and marking the whole header `data-dock-hide` is enough
when nothing in it is needed. Forum is the example
(`packages/user/Forum/ui/src/lib/own-chrome.ts`, `components/community-shell.tsx`).

## 4. Never navigate to another app — there

- A plain link to another app needs nothing: the library hands it to the
  dock, which shows that app in its frame. Write links to apps this way.
- A link with `target="_blank"` is for an address OUTSIDE the network's
  apps (a developer's site, an account's own site): the dock opens the tab,
  and an installed dock hands that to the person's browser. If such a link
  names an app the dock shows, the dock shows it in the frame all the same
  (2026-12-11: the store's "Open" sent an installed person to the browser;
  Home's README, decision 37). Do not use it to open an app.
- `dock.open(app, path)` asks for another app by code.
- Do not build another app's address and do not call `location.assign` with
  one, framed or not.
- A page of YOUR OWN that is shown at the top and never in a frame (an
  invite's accept page): `dock.leave(href)`, or a link to it with
  `target="_top"`. The frame cannot move the tab (its sandbox); the dock
  does, for the app in front, to that app's own host only.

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
  through your own plugin by its id and shows only the record. (The Wallet
  and Profiles have one; Contacts' answers an app's suggestion of a contact:
  `Contacts/ui/approve.html`, the smallest example.)
- It must work in a frame of the dock (sections 1 to 3). Keep it small: no app
  chrome, the question, the two buttons.
- WHO IT IS FOR, in the dock, is the dock's account: ask the library
  (`account.current`, `account.refresh()`) or go by your plugin's state. Do
  NOT ask your own host (`/common/whoami`) there: the dock enters no app's
  host (2026-12-10: no round per app), so it answers "nobody" and the page
  has no way on. (The Wallet's approval page did, and "Create invite"
  stalled: `Tokens/ui/src/approve/main.ts hostAccount`.) Show a request only
  to the account it was made as.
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
| its height | who the dock is signed in as: the page's account |
| a page of its own the tab should go to (`dock.leave`) | the user's preferences, in its hello and whenever they change (section 10) |

`dock.onRoute(handler)` lets a page that moves within itself take a route
without a reload.

## 9. A welcome page (an app with a question for a new account) — there

The dock leads a new account through a short welcome: a list of apps, each
shown once at the fixed path `/welcome.html?inviter=<account>&invite=<id>`
(both are left out where the dock knows no inviter). Home's README, decision
21, has the list and the reasons. For such a page:

- It is an ordinary page of the app in the dock (sections 1 to 4): one
  question, its buttons, no header, Apple's sizes on a phone. It acts
  through its own plugin as the account.
- WHEN IT IS DONE, whatever the person chose, it asks the dock for Home:
  `dock.open(dock.app)`. The dock goes on to the next step, or shows its
  landing page. It tells the dock no answer.
- It works at the app's own address too: there `await dock.ready` is null,
  and done goes to the app's own page.
- It offers nothing twice (what was already done is said, with "Continue").
- THE INVITER'S NAME IN THE ADDRESS IS A CLAIM. Before the page names an
  inviter it reads the invite's record (`giftInvite(id)` of the invite
  service, asked through the page's own host: `ui/src/invited.ts`, the same
  few lines in each app) and holds to it only if that invite was used, made
  the signed-in account, and was paid for by the account named. Otherwise
  it names nobody. Nothing is done without a press, and no figure is shown
  that was not read from the chain.

Profile, Contacts and Favor are the examples (`<App>/ui/welcome.html`,
`src/welcome.ts`).

## 10. The user's preferences, and no header of your own — there

**The user's preferences.** A person chooses how the network looks for them
in the dock's Settings (the account panel, "Settings", "Appearance": Dark,
Auto or Light; Auto is what the device prefers, live). It is THEIR
preference, per account, and EVERY PAGE OF THE NETWORK IS EXPECTED TO HONOUR
IT, in the dock and at its own address. `appearance` is the first key of
`UserPreferences`; a later one (reduced motion, a language) is one more key,
read and told the same way.

*How a page honours it.* Mostly by doing nothing: write the page for the
device, the ordinary way, and load the library. A page whose colours come
from any of these follows the person's choice with no code:

- `@media (prefers-color-scheme: dark|light)` rules in its own style sheets
  (when the choice is Dark or Light the library answers those rules with the
  choice; when it is Auto they are left to the device);
- the shared theme's root class `dark` / `light` (shared-ui): held to the
  scheme;
- `light-dark()` and system colours: `color-scheme` is set on the root;
- a rule of its own under `:root[data-scheme="dark"]` / `"light"`.

So a page needs BOTH palettes. One palette is a fault, in either direction.

*How to read it* (what a page draws itself: a canvas, a chart, a terminal):

```ts
import { preferences } from "@psibase/common-lib"; // or "/common/common-lib.js", or "…/account"
preferences.current;   // { appearance: "dark" | "auto" | "light" }
preferences.scheme;    // "dark" | "light": what the appearance comes to on this device
const stop = preferences.subscribe((prefs, scheme) => redraw(scheme));
```

Do not ask `matchMedia("(prefers-color-scheme…)")` for colours: it answers
for the device, not the person. `subscribe` tells of every change: the
person chose (in this tab, in another, in the dock above the page), the
device turned while the choice is Auto, another account came in front.

*Before the answer arrives* there is nothing to do, because there is no
wait: the preferences are read as the library is read. Put
`<script src="/common/preferences.js"></script>` in the page's `<head>`,
before its style sheet (a plain script, not a module, so that it is read
before the first picture): the page's first frame is then already in the
person's scheme at its own address too. In the dock a frame is not shown
until its page has said hello, by which time the library has run. Declare
`<meta name="color-scheme" content="dark light">`, never one scheme.

*Whose, and where from.* The preferences of the account in front on this
device; signed out, nobody's: Auto. The dock keeps them for every page of
the network in a cookie of the network's own domain (`psibase-preferences`),
which is how a page at its own address has them before it draws, and it
says its account's to each page under the bar (its hello, and a
`preferences` message), which is what a page in the dock goes by. An app
does not set them (`keepPreferences` is the dock's): the one place a person
chooses is the dock's Settings. Nothing is kept there that matters to
anybody's safety, because any page of the network can write that cookie.
`takeDockPreferences()` is for a page the dock frames that keeps its own
words with the dock (the sign-in page).

**No header.** The dock's bar already says which app this is and who is
signed in. In a frame (`!ownsTab()`) a page draws no strip of its own across
the top: no app name, no account, no sign-in button, no link home. Mark what
goes with `data-dock-hide` (the library hides it in the dock), and move any
control the strip held that a person needs into the page. A phone's section
bar goes at the bottom (49 pt, above the safe area). Where a signed-out card
would offer "Log in", it says where to sign in instead (the bar's top
right). `demo/e2e/scheme-walk.mjs` checks all of this for every app.

**The keyboard.** The dock gives the keyboard to the app in front; a page
focuses its own field when `document.hasFocus()` and does not need (and
does not get) `focus-without-user-activation`.

## 11. An app's settings for a user — everywhere

THE RULE (decided 2026-12-10): what an app keeps for a user is a file in the
user's own Files, `files.<network>/@<user>/apps/<app>/<name>`, SEALED BY THE
VAULT WITH A KEY OF THE APP'S OWN for that account. A user's files can be
read by anybody, so the file is ciphertext. ALL ENCRYPTION AND DECRYPTION IS
DONE IN THE VAULT AND THE RESULT PASSED BACK: an app sends bytes and gets the
sealed bytes, sends sealed bytes and gets the bytes; it never holds a key.
The vault takes the key from who asks (the app's origin, as the Supervisor's
host reports it), so an app cannot name another app; and what it seals is
bound to the account, the app and the file's name. The key comes from the
passkey, so the settings follow the account to every device that has it. Not `localStorage` as the store of record, and
not a new table on chain. Browser storage is the CACHE (the page's first
picture); Files on the network is the store. (Two more stores a person will
choose between later, `x-ipfs` at their provider and their own local app,
fit the same interface.)

The one way to do it is the library's helper (`settings.ts`):

```ts
import { openSettings } from "@psibase/common-lib";
const settings = openSettings({ account, app, name: "preferences", defaults, clean, cache, seal, store });
settings.get();                 // at once, from the cache
settings.set({ … });            // shown and cached at once; ONE write after the last of a burst
settings.subscribe((values) => …);
await settings.load();          // reads the file and reconciles: the file is the truth,
                                // unless this device has a change it never wrote.
                                // false: no file to go by now (the vault is locked):
                                // the cache stands, the page is never held up
```

The document is pjson (`{ v, at, values }`); the file is what the vault made
of it (AES-256-GCM, bound to the account, the app and the name; pjson too).
`seal` and `store` are two small interfaces (`SettingsSeal`: the vault's
`seal` / `open` of bytes; `SettingsFile`: `read` / `write` of the file).
Reading asks the person nothing, ever.

HOW IT IS DONE (built 2026-12-11), and what an app writes:

```ts
import { clientPlugin, openSettings } from "@psibase/common-lib";
const plugin = clientPlugin<Methods, Events>();
const settings = openSettings({
    account, app: "myapp", name: "settings", defaults, clean, cache,
    // The vault's two calls for THIS app's data: bytes in, bytes out, no key.
    seal: { seal: (plain) => plugin.seal("settings", plain, account), open: (sealed) => plugin.unseal("settings", sealed, account) },
    // The file, through the app's own client plugin, which asks the Files app's plugin (`ipfs.apps`):
    store: { read: () => plugin.call("settings_read", {}), write: (bytes) => plugin.call("settings_write", { bytes }) },
});
```

1. THE KEY. The vault's secret comes from the passkey, so the settings key
   is the same on every device that has the passkey (the Vault's README, "V
   comes from the passkey"; an account with a second passkey is the case
   left). EACH APP HAS ITS OWN KEY: two apps of one account have unrelated
   keys, and an app can never be given another's, or its own.
2. `seal` / `unseal` (`clientPlugin().seal(name, bytes, account)`): a host
   call any app's page can make. The Supervisor's frame carries it to the
   vault's frame (`ks/seal`, `ks/open`) and decides WHOSE DATA it is before
   the vault is asked (`Supervisor/ui/src/host/seal.ts`): the app is the
   ORIGIN of the page that posted (in the dock: the app the dock made that
   frame for), there is no field that names one; the account is the one the
   page's host runs as, and a request for another is refused
   (`another-account`); a name is `[a-z0-9][a-z0-9._-]{0,63}`; at most
   262,144 bytes. The terminal page is given nothing. NOBODY IS ASKED
   ANYTHING: a locked vault is the code `locked`, and the helper keeps the
   device's copy and tries again at the next load. Changed bytes, or bytes
   sealed for another app, account or name: `refused`.
3. THE FILE. An app reaches its folder `@<user>/apps/<app>/…` through the
   Files app's client plugin (`ipfs.apps`: `app_read`, `app_write`,
   `app_list`, `app_remove`, `app_usage`, `app_request`), called by the
   app's OWN client plugin: Files sees which app calls (the broker's stamp)
   and holds it to that app's folder and the quota the user gave it. The
   user grants once (Files' own approval page, with the amount), sees every
   app under "Apps" in Files, and can change the amount or end it. A write
   is ONE transaction (the bytes and `setAppPath`), paid from the user's
   fuel, with no question: the grant is on the chain and the chain checks
   it, and the Supervisor signs exactly that shape for the page's own app
   and nothing else of Files' (`host/consent.ts`, "AN APP'S FOLDER").
   One chunk a file (1,048,576 bytes), the files tier only, for now.
4. THE USER'S PREFERENCES (section 10) are in the dock's file
   (`@<user>/apps/home/preferences`: the dock's Settings is the one place
   they are chosen). Another app cannot read that file, by design; it asks
   the library. On a device where the dock has not run for the account, a
   page at its own address has no cookie: THE SUPERVISOR'S FRAME under that
   page learns them itself, as soon as the page is the account's (it
   fetches the dock's file, has the vault open it as the dock's data of the
   account the page is signed in as, takes ONLY the preferences,
   `appearance`, and keeps them in the network's cookie with the library's
   own writer; never over what the device already has). So an app built
   with ANY version of the library is right from its next page on. A page
   built with this library also asks the frame (`user-preferences`) and
   takes the answer at once. That first page's first picture may be the
   device's own scheme; every page after it is right from its first frame.
   The file is read by the Files service's two doors that another origin
   may read (`resolve`, then the one block by its content id), with the
   user's token where the node asks who reads.
   (`Supervisor/ui/src/host/user-preferences.ts`, `files-door.ts`,
   `host-entry.ts learn`.)
5. THE DOCK has its folder by the network's default (Files `AppDefault`,
   64 KiB, set by the Files package's install): its small file is written
   with no question at all. A user sees it under Apps in Files and can end
   it; the dock then keeps the device's copy and asks for nothing.

THE HELPER, beyond the above: it reads the file before it writes anything
(a device that has not seen what the account keeps would write over it);
where this device's change is the later one it holds over the file KEY BY
KEY; and it asks the vault only when the file's bytes changed since this
device last made its copy equal to them (a digest of the stored bytes is
kept with the copy), so an ordinary load opens nothing.

Home's appearance and favourites are kept this way. Still on the device
only, and belonging here: Contacts' list and nicknames, Profiles' "Not
now", Forum's read positions (each needs a client-plugin method pair like
the dock's `settings_read` / `settings_write`, or `app_list` for more than
one file, and the `openSettings` lines above; none needs anything new of
the platform).

## 12. A plugin's question to the person (`host::ask`) — the modal

gofractally/psibase: `Supervisor/ui/src/host/ask.ts` (the supervisor's half,
built), common-lib `clientPlugin().onAsk` (the dialog page's half, built). The
dock's half (the modal) is the dock's to build against this section.

A client plugin can put a yes/no question to the person:
`psibase_client_plugin::host::ask(Question { title, text, choices })`, answered
with the index of the choice taken. In a browser:

**WHO IS ASKED ABOUT WHOM.** `asker` is the app whose plugin called
`host::ask` (the broker's stamp on the call). `page` is the app of the PAGE
whose call started the chain of requests: the supervisor's own knowledge of
the window that made that call (its origin; under the dock, the app the dock
made that frame for). Not the plugin that called last, and never anything in
a plugin's arguments or a page's message. For A's page → A's plugin → B's
plugin → C's plugin, a question of C's has `asker` C and `page` A.

**`asker` == `page`: nobody is asked, and the answer is yes at once.** You
never have to ask your own app to do something while you are in it. No
message goes to the dock or to any page, with or without a dock. Whatever
that app wants confirmed, its own page confirms before it calls its plugin.

**`host::ask` is a question to the person, not an authorization.** A yes
grants nothing by itself: what a transaction needs before it is signed is the
supervisor's consent check, unchanged (`host/consent.ts`). An app in front
answering yes to itself is the trust that app's page already has: it could
have called the same plugin method without asking.

**`asker` != `page`, under the dock: a modal with the ASKER's own dialog.**
The supervisor shows no text and draws nothing. The dock draws a modal (not
full screen on a desktop) whose title bar says who asks, and whose body is a
NEW frame of the asker's app at the fixed address

```
https://<asker>.<root>/ask.html
```

**`asker` != `page`, no dock** (a page at its own address, the terminal
page): declined, `declined: this client cannot ask that question yet`.

### The messages

All in the envelopes the dock already speaks: supervisor → dock is
`{ type: "CLIENT_PLUGIN_MESSAGE", channel, action, …, payload: { kind: <action>, … } }`
(the members beside `action` are repeated in `payload`, whose `kind` is the
action: the dock's reader goes by `payload.kind`); dock → supervisor is
`{ type: "CLIENT_PLUGIN_REQUEST", channel, action, … }`. `id` is a number of
the supervisor's own. The dock's channel is `dock/<page>`: the dock's own
channel name for the app whose page was in front (it need not be open).

| # | Who → whom | Message |
|---|---|---|
| 1 | supervisor → dock, `dock/<page>` | `{ action: "ask-open", id, asker, page, payload: { kind: "ask-open", id, asker, page } }` |
| 2 | dock → supervisor, `dock/<page>` | `{ action: "ask-opened", id, ok: true }` once the modal with `<asker>`'s `/ask.html` is up; or `{ action: "ask-opened", id, ok: false, why }`, `why` one of `"not-installed"`, `"no-press"`, `"busy"`, `"dismissed"` |
| 3 | dialog page → supervisor, on the page's own channel (carried by the dock like any page's) | `{ action: "ask-ready" }` |
| 4 | supervisor → that page, same channel | `payload: { kind: "ask", id, from: <page>, text, data? }` |
| 5 | that page → supervisor, same channel | `{ action: "ask-answer", id, answer: "yes" \| "no" }` |
| 6 | supervisor → dock, `dock/<page>` | `{ action: "ask-done", id, payload: { kind: "ask-done", id } }`: take the modal down, the app that was in front is in front again |
| – | dock → supervisor, `dock/<page>`, any time after 1 | `{ action: "ask-dismissed", id }`: the person closed the modal. A no. Answered with 6. |

`text` is the plugin's `title` and `text`, each on a line of its own (an empty
one left out), at most 1,024 characters (UTF-16 units); `data` is bytes
(`Uint8Array`), at most 16 KiB, there only if the plugin's question carried
some (today's `Question` in Rust has no such field: it is always absent).
Both are the asker's plugin's words for the asker's own page: the supervisor
bounds them and reads neither. The `choices` are not passed: a dialog answers
yes or no, and yes is answered to the plugin as the first choice (`0`), as a
terminal answers it.

### What the plugin is answered

Yes: `0` (the `u32` index `host::ask` returns). Everything else is a failure
of the kind `declined` (`Error::kind() == kind::DECLINED`; the text begins
`declined: `), with why:

| When | Sentence after `declined: ` |
|---|---|
| no dock (and `asker` != `page`); no page's call at the root | `this client cannot ask that question yet` |
| the dialog answered no | `you answered no` |
| the dialog answered something else | `the answer could not be read` |
| the person closed the modal (`ask-dismissed`, or `why: "dismissed"`) | `the question was dismissed` |
| no `ask-ready` within 15 s of `ask-opened` | `this app has no permission dialog` |
| no answer within 120 s of the plugin's asking | `the question was not answered in time` |
| the dock said nothing within 120 s | `the question could not be shown in time` |
| `why: "not-installed"` / `"no-press"` / `"busy"` | `the app that asks is not installed` / `the question was not answered` / `another question is being shown` |
| another question is open for this dock | `another question is being asked` |
| the asker's seventh question in a minute | `too many questions were asked in the last minute` |
| over the bounds | `the question is too long` / `the question's data is too large` |

### What the supervisor enforces

- `asker` and `page` as above; neither is ever taken from an argument.
- Only under the dock: the page at the root is one the dock carries, and the
  dock's page is the supervisor frame's parent and the top window, at the
  dock's origin. `ask-opened` and `ask-dismissed` are taken only from that
  window at that origin, on the channel the `ask-open` went out on, for the
  id that is open. (The proof the outside-hosts actions use.)
- The question (4) is sent only to a page of the ASKER's app that the dock
  carries and that said `ask-ready`, and only after `ask-opened { ok: true }`
  (a ready that came first is answered then). A ready from any other app's
  page, or from the asker's app when no question of its plugin is open, gets
  nothing, then or later. No ordinary page is ever sent a question: not the
  page that was in front, not the asker's own.
- The answer (5) is taken only from a page the supervisor sent that id to,
  once. Another app's page naming the id is ignored.
- One question at a time for a dock; a second is declined at once and nothing
  is sent for it. At most 6 a minute from one asker. 120 s in all.
- `ask-done` is sent whenever an `ask-open` went out, unless the dock itself
  refused it (`ok: false`): after an answer, a timeout, a missing dialog, an
  `ask-dismissed`, a word of the dock's that could not be read, and when the
  dock never said whether it opened.

### What it takes on the dock's word

That the modal is up, that its body is `<asker>`'s `/ask.html` (the supervisor
cannot see a carried page's address: which app a carried channel is the view
of is the dock's word already), and that the person closed it. This adds no
trust the dock does not have.

### What the dock must do

- On `ask-open`: if `asker` is not an app the account has, answer
  `not-installed`; if a modal is up, `busy`. Otherwise draw the modal over
  the app in front: the title bar names `asker` (and `page`, when the two
  differ they always do here), in the dock's own text; the body is a new
  frame of `https://<asker>.<root>/ask.html` and nothing else. Then answer
  `{ ok: true }`. Draw none of the question's text: the dock is not sent it.
- Carry that frame's channel like any page's of `asker`, and carry two more
  actions for it: `ask-ready` and `ask-answer` forward, and the payload kind
  `ask` back. Carry them for no frame but a modal's.
- On `ask-done` for the id: take the modal down. Always expect it.
- If the person closes the modal: `ask-dismissed`, and wait for `ask-done`.
- The supervisor sends nothing when its 120 s end other than `ask-done`.

### What an app's dialog page must do

Serve `/ask.html`, framable by the dock (section 1). Keep it small: the
question and two buttons, no header (the modal's title bar says who asks).

```ts
import { clientPlugin } from "@psibase/common-lib";
const stop = clientPlugin().onAsk((question) => {
    // question.from: the app whose page the person was using (the supervisor's word)
    // question.text, question.data: exactly what YOUR plugin passed to host::ask
    show(question, (yes: boolean) => question.answer(yes ? "yes" : "no"));
});
```

`onAsk` says `ask-ready` once the page's channel is open and does so only on
`/ask.html`; on any other page it does nothing. Answer from the person's
press, once (a second `answer` is dropped). The page need not close itself:
the dock takes the modal down. Draw `text` as text (it is your own plugin's,
but it may hold what another app passed your plugin). An app without
`/ask.html` cannot ask across apps: its plugin is answered
`declined: this app has no permission dialog` after 15 s.

## Rules that do not change

- A page reaches its own app's plugin and no other.
- No page of an app holds a token or sets a session.
- Nobody but the owning app asks about its actions: the dock shows whose
  page is speaking and switches; it never draws the question.
