# An app's page in the dock: what to build against

gofractally/psibase#2444. For the builders of app pages (wallet,
bridge). The same page must work in a frame of `home.<network>` and
at the top of its own host. Everything below is in common-lib
(`@psibase/common-lib`); an app adds no message code of its own.

Every part below is on `claude/home-dock`.

## 1. Let the dock frame your pages — there

Every page of the app, the approval page included, is served with

```
frame-ancestors 'self' home.{{root}}
```

in the app's own content policy. Nothing else may frame it.

**THE APP STATES THIS ITSELF. NOTHING ADDS IT FOR YOU.** A site that sets no
policy gets the default, and the default is `frame-ancestors 'self'`: in the
file store (`Ipfs/query-service/src/site.rs`, `DEFAULT_CSP`) and in the old
store (`Sites/src/Sites.cpp`, `DEFAULT_CSP_HEADER`), the same words. Neither
names the dock, and neither HttpServer nor the dock puts it in on the way:
what HttpServer does for the dock is about the SESSION (it serves the
document of a frame the dock asks for without one, section 2), never about
who may frame the page. So:

- an app whose site is in Files writes its whole policy in
  `site-settings/_csp` of its package (Forum's is the example), an app
  folder in its `site/_csp`; an app still in the old store sets it with
  `sites.setCsp` in its `postinstall.json`;
- that policy names `home.{{root}}` in `frame-ancestors`
  (`{{root}}` is filled in by the node with the network's own host);
- **an app with no policy of its own cannot open in the dock.** The browser
  refuses to draw it there, its page never says hello, and after a moment
  the dock says "<App> cannot open inside this page" and offers a tab of
  its own (Home `desk.ts` `whyNotShown`). Escrow was found exactly so
  (gofractally/psibase#2514: it had the default), and the Bitcoin wallet
  with a policy of its own that forbade every frame.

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
A transaction such a page sends gives the same signal in Home as any other
(section 15, "Home shows that a transaction went out"): the legacy frame
under your page says the word itself.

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
| | whether it is shown to the person, in its hello and whenever that changes (section 13) |

`dock.onRoute(handler)` lets a page that moves within itself take a route
without a reload. A page that has used a fragment of its address (a link's
private part) takes it back by replacing its own address, at the same path
and query, without it (`history.replaceState`): the dock no longer keeps
that fragment for a later load of the place. What the dock keeps follows
whether the page is in front or not; the dock's own address follows only
while it is. A sign-in keeps the place and its fragment anew, from the
dock's address as it is then, so a fragment taken back in front is not
handed to the page after the sign-in either: a page that still needs it
keeps it itself.

**The dock loads every page of the frame.** A framed page does not load
another address in its own frame. The library sees to it for a plain link to
another page of the app (a press the page did not handle itself) and for a
route the dock names on a page without `onRoute`: it asks the dock, which
loads the page in the frame. Where the page's own script would call
`location.assign` for a page of the app, call `dock.go(href)`: on a page of
its own it is `location.assign`; in the dock it asks the dock and, if the dock
refuses, rejects with a `DockRefused` whose `message` is a sentence to show.
A refusal nobody awaits (a link) is shown by the library as one line on the
page, or handed to `dock.onRefused(handler)`.

**The hello.** For each page the dock loads in a frame it makes a fresh word.
The library asks for it as it starts, and its one hello carries the word and
the page's own path back; the page is taken as there only then. A page says
no hello of its own, and a page the frame loaded by itself (not through the
dock) is given no word and stays covered.

## 9. A welcome page (an app with a question for a new account) — there

The dock leads a new account through a short welcome: a list of apps, each
shown once at the fixed path `/welcome.html`. THE DOCK HANDS THE PAGE
NOTHING: its address carries no inviter and no invite, and the dock holds
neither. Home's README, decision 21, has the list and the reasons. For such
a page:

- It is an ordinary page of the app in the dock (sections 1 to 4): one
  question, its buttons, no header, Apple's sizes on a phone. It acts
  through its own plugin as the account.
- WHEN IT IS DONE, whatever the person chose, it asks the dock for Home:
  `dock.open(dock.app)`. The dock goes on to the next step, or shows its
  landing page. It tells the dock no answer.
- It works at the app's own address too: there `await dock.ready` is null,
  and done goes to the app's own page.
- It offers nothing twice (what was already done is said, with "Continue").
- EXPECT NO INVITER FROM THE DOCK. Who brought the account in is not the
  dock's to say, and a name in an address would be a claim anybody can
  write. A page that speaks of somebody learns who from its own app, as the
  account, and names nobody where its app does not bear it out. Nothing is
  done without a press, and no figure is shown that was not read from the
  chain.

Profile is the example (`Profiles/ui/welcome.html`, `src/welcome.ts`).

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
A page that leaves the script out and has the library only as a module is
drawn once with no scheme said whenever the module is not in the browser's
cache (the network's front page was, until 2026-12-12). Your style sheet
may be inline or a file: one that is a file is answered in the first frame
it counts in, before that frame's styles, not one frame late. What the
library cannot answer in time is a sheet it cannot read (another origin's)
and colours a script asks the device for.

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
of it (AES-256-GCM, bound to the account, the app and the name; one packed
record: Vault ui `sealed-data.ts`).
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
   262,144 bytes. NOBODY IS ASKED
   ANYTHING: a locked vault is the code `locked`, and the helper keeps the
   device's copy and tries again at the next load. Changed bytes, or bytes
   sealed for another app, account or name: `refused`.
   IN THE TERMINAL (`psicl`) the same two calls are the host calls
   `app_seal(name, bytes)` / `app_open(name, sealed)` of a view or a
   plugin. They are made to psicl, THE CLI SUPERVISOR; its broker stamps
   the app of the module that asked (no argument names one; a request
   whose chain of calls is not that app's own is refused), and the cli
   supervisor asks the terminal's vault process, which seals and opens
   with the same key, bound text and wrapping as the browser's vault
   (`rust/psibase_vault/src/sealing.rs`). No key goes into a module.
   WHO MAY ASK `as` ANOTHER APP, everywhere: only the dock, and only as
   `home`. On the web the dock's frame asks as `home`; in the terminal
   psicl's own shell (its Settings) is the dock, and
   `AppSealCall::of_the_shell` gives it `home` and refuses every other app
   (`rust/psibase_broker/src/broker.rs`, held by a test).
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

## 12. Reaching another account that is online, with no transaction — there only

`dock.peer` (common-lib `dock.ts`) passes a small message between YOUR app's page under one account's dock and
YOUR app's page under another's, while both are online: the offer and the answer of a direct connection, say. No
action, no block, nothing stored. It exists only in the dock: at your app's own address every call rejects with
`PeerError` code `not-in-dock`.

```ts
import { dock, PeerError, PEER_MAX_BYTES } from "@psibase/common-lib/account";

const stop = dock.peer.onMessage(({ from, instance, data }) => { /* the node's word for the account and its instance */ });
await dock.peer.present();                     // this page takes messages for (account, this app) from now
if (await dock.peer.isPresent("bob")) await dock.peer.send("bob", envelope);   // every instance of bob; <= PEER_MAX_BYTES (4096)
await dock.peer.send("bob", envelope, instance);                               // that one instance only
const call = dock.peer.call("bob", request, { onReply: ({ from, instance, data }) => {} });
const all = await call.replies;                // 0..N, when its 15 s are up or after call.close()
const mine = await dock.peer.instance();       // this dock's own instance id
const { stun, turn } = await dock.peer.iceServers();   // empty lists today
```

- **What you send is an envelope of YOUR APP'S PUBLISHED MESSAGE SCHEMA**, and nothing else passes. Your app
  declares its message types once (Rust: `psibase_client_plugin::messages!`; each a name, a pssz type, `clear` or
  `sealed`), serves the packed schema as the file `/message-schema` of its site, and packs every message in the one
  envelope `{ app, type, version, sealed, body, id? }` (`Messages::pack`). The dock reads the envelope's HEADER,
  on the way out and again on the way in, and checks: `app` is your app (the dock is the witness: the frame it
  made), `type` is in your schema at that version, `sealed` is set exactly where your schema says sealed. It never
  reads a body. Refusals: `bad-envelope`, `unknown-type`, `no-schema` (your app publishes none: it sends
  nothing). An envelope that fails on the way in is dropped. The whole design, with Chat as the first user:
  `packages/user/Chat/MESSAGE-SCHEMA.md`. (Strict is one constant, `PEER_SCHEMA_STRICT` in Home
  `ui/src/peer-schema.ts`; whether it stays strict or becomes warn-and-pass AWAITS THE OWNER.)
- **The address is (account, app, instance), and you never say the app or your own instance.** The dock knows the
  app by the frame it made for you and says it to the node; what you send reaches the same app's page of the other
  account and no other app's. An INSTANCE is one dock's connection to the node (a browser profile, an installed
  app, a terminal): the node gives it an id when it connects. Sent with no instance, a message goes to every
  instance of the account; what arrives says which instance sent it, and you may address that one (`no-instance`
  if it is gone). An instance id is a routing label, not a key: nothing on chain, no per-device secret; it is
  authentic only in that its connection proved the account to the node. VISIBILITY (a working default, NOT YET
  RULED BY THE OWNER): the id is fresh for each connection, so another account cannot tell two sessions of one
  device apart from two devices, nor follow a device across reconnects. A stable id and a name for the account's
  OWN instances (kept sealed in its settings in Files) is designed and not built.
- **Calls.** Your schema may pair two types as a call: `{ name, request, reply }`. It only documents what a peer
  answers with. A request carries an `id` in its envelope (`Messages::pack_call`) and may reach several instances,
  so there are 0..N replies; each is handed to you with the replier's full address and THE DOCK NEVER PICKS among
  them. The dock passes a reply only for a request that waits for it (15 s), from where the request was sent, once
  from each instance, and lets a reply out only to the instance that asked: otherwise `unsolicited-reply`. A call
  is live only: never put one in a mailbox. (Types alone, or types and calls: AWAITS THE OWNER; the pairing is a
  module of its own on both sides.)
- **`send` resolves when the node took the message**, never when (or whether) somebody received it: nobody is told
  that. An answer, if one comes, comes to `onMessage`. Rejections: `too-large`, `rate` (20 at once, then 2 a
  second, for the whole account), `unreachable` (the other account's provider is another node: not built yet),
  `frozen` (the signed-in account's owner froze it: the node takes nothing it sends, and `isPresent` rejects with
  the same code where the node says so before the question's time is out; it is still delivered to, but never
  answers another account's `isPresent`, its dock's answer being itself something it sends: to the asker it is
  an account that is away), `unavailable`, `signed-out`, `bad-arguments`, and those above.
- **Who is let through is the receiving account's dock's decision**: its contacts, and answers to what its own
  page of your app just sent that account; from anybody else three messages an hour (a "request") and no more.
  `isPresent` is `true` only from the dock of an account that has the asker in ITS contacts; otherwise `false`
  after a few seconds, the same as for an account that is away, unless the question itself is refused (by the
  node: `rate`, `frozen`; or with `not-in-dock`, `signed-out`, `bad-arguments` or `unavailable`, as a `send` may
  be: all above). ON A NETWORK WHOSE DOCK IS HANDED NO CONTACT LIST (the base system's own) nobody is a contact:
  `isPresent` is never `true`, and what your page sends an account is let through only as an answer to what that
  account's own page of your app just sent, or as a request: three an hour for each sender (twenty an hour from
  all senders together), the rest dropped.
- **Seal the body yourself** for the account it is for, and declare the type `sealed`: the node passes the bytes
  on and could read them. A `clear` type is for what must be readable by somebody who has no key yet, and should
  be signed and carry no content.
- **While your page is closed** the dock takes messages for your app only if the account's Settings say your app
  may reach it then ("May reach you when closed": on for `chat`, off for every other app until the account turns
  it on). It then holds them for a minute, says in its own bar who is trying to reach the account in which app,
  and loads your page in the background; they are handed to your page when it calls `present()`. So: call
  `onMessage` and then `present()` as your page starts, on every page of yours that should take them.

## 13. Shown or not: no periodic work in the back — there

THE RULE: **an app does no periodic work while its page is not shown to the
person, and reads once when it is shown again.** No timer that reads the
chain, no poll, no clock drawn every second, no hashing, no animation loop.
News the host delivers (your plugin's events) may still arrive; what it
calls for is read when the page is shown, once, not as each event comes.

WHY YOU CANNOT TELL BY YOURSELF. The dock keeps the page of every app a
person opened and draws only the one in front. The browser's own word,
`document.visibilityState` (and `document.hidden`, and the
`visibilitychange` event), is about the TAB: in a frame that is not drawn it
still says "visible", nothing fires when another app comes to the front, and
timers run at full rate. A page that went by the document hashed, polled
and drew behind another app (found in Mining, 2026-12-12). The dock knows
which app is in front and tells every page (Home's README, decision 40).

HOW TO ASK. One helper, in the dock and at your own address alike:

```ts
import { dock } from "@psibase/common-lib"; // or "/common/common-lib.js", or "…/account"

dock.visible();                       // is this page shown to the person now?
const stop = dock.onVisibility((visible) => {
    if (!visible) pause();            // stop what repeats
    else refresh();                   // read once, and go on
});
const end = dock.every(30_000, refresh);  // in place of setInterval: runs only while shown,
                                          // and once at once when the page is shown again
```

- SHOWN means: your app is the one in front in the dock (for an approval
  page: the app it was put on top of is) AND the dock's own tab is visible.
  Another app brought forward, the dock's landing page, the tab hidden, the
  installed app put away: all one thing to you, `false`.
- AT YOUR OWN ADDRESS there is no dock, and the same calls answer by the
  document's own visibility. Write the one code path.
- DO NOT read `document.visibilityState`, `document.hidden` or listen for
  `visibilitychange` yourself, and do not call `setInterval` for work that
  is for the person's eyes.
- A page loaded in the back is told so in the dock's hello, before
  `dock.ready` resolves; until the dock has said anything the document's
  word stands.
- `dock.every` keeps ONE RUN AT A TIME: where your work returns a promise
  (an `async` read), a turn that comes before it has settled is skipped, a
  tick's and the one on return alike. Write no guard of your own for that.
  Work that throws, or a promise that is rejected, does not stop the
  period: the fault is said and the next tick comes.
  A promise that NEVER settles is given up after five periods (said once
  in the console) and the work is run again: it is not held for good.
- With React Query, hand it the same word once, in the page's entry:
  `focusManager.setEventListener((set) => dock.onVisibility(set))`; then
  `refetchInterval` stops in the back and a stale query is read again on
  return. (No app that opens in the dock today uses `refetchInterval`:
  this line is the library's documented way, not something a test here
  runs. The Bitcoin wallet's folder app does,
  `apps/btc-wallet/site/src/hooks/use-wallet.tsx`, and needs this line
  when it is put under the bar.)
- What must go on while nobody looks (waiting for a window you opened to
  close, a transaction already sent) is not "periodic work for the page":
  let it finish.

The dock does not stop anything for you: it cannot reach into your frame.
Examples: Favor (`ui/src/app.tsx`, its 30 second read), the Wallet's
approval page (`Tokens/ui/src/approve/main.ts`).

## 14. When the dock asks your plugin something by itself — there

The dock asks apps' plugins for what its own bar and home screen show (a
balance, a count, who an account is): its page calls your plugin on a
channel of its own, `dock/<app>`, and the host takes that call as your
app's own view calling its plugin. So that being asked can never cost the
person anything, SUCH A CALL ONLY READS. While your plugin answers one,
and in everything it calls on the way:

- NOTHING IS SIGNED: `submit`, `submit_under`, a joined transaction and a
  write into your folder of the person's files are refused, on every
  branch of the host's check.
- NO KEY OF THE PERSON'S IS USED: `app_decap`, `app_sign`, `app_publish`,
  `app_seal`, `app_open`, every `vault_*` call, and an answer to a key ask
  (`key_answer`).
- NO OUTSIDE HOST IS REACHED (`outside`).
- NOBODY IS SHOWN OR ASKED ANYTHING: `present`, `ask`, `background_ask`.
  Another app's plugin that needs the person's approval on the way answers
  `needs-user`; no page is put on top and no page is told a request waits.

A host call your plugin makes by a name the plugin library
(`psibase_client_plugin`) does not have is refused in such a call, as the
calls above are.
Each is the host's own failure, in one sentence that begins
`host: ... this call may only read`. Everything that reads goes on as
ever: `query`, `read`, `subscribe`, calls to other plugins, your tables,
your events, your public keys (`app_pub`, `app_xpub`).

WHICH CALLS THESE ARE is the host's frame's word, never your plugin's and
never a page's: on the dock's own channel EVERY LIVE QUERY, and EVERY CALL
that the dock does not say a press of the person is behind. The dock says
so (`intent: true` beside the call; Home `carry.ts` `intent`) only for
what the person does in the dock's own UI, of an app it means by name
(adding and removing an app in the store, taking or dismissing a changed
key). A call that says nothing only reads: a caller that forgets the word
is refused the first time its plugin tries, and opens nothing.

WHAT THIS MEANS FOR YOUR PLUGIN: a method the dock may ask by itself (a
`badge`, a live query of your view) must answer from what it can read.
Do not send, open sealed data with the person's key, or ask for approval
in it; if the answer needs any of those, answer without it and let your
own page do the rest when the person opens it. A page of your app (in the
dock or at your own address) is not held to this: its calls are the
person's, as ever.

WHAT SUCH A CALL STARTED STAYS A READ, also after the call is answered or
let go of (with the one limit below): a call your plugin made to another
plugin on the way, and a task of your plugin's own that began in it and
only pauses and asks. Each is refused what the call was refused, in the
same words. A task that is to act for the person begins at an entry that
is no read's: at `login` (the first thing your plugin is told when it is
started), at an item of a subscription, or in a call of your own page. (A
call that shows a stored action of yours is held the same way.)

The same holds on the legacy path for what the dock has the frame ask a
plugin when a role is used (`render`, `working-on`, `level` and `wrap` of
the roles hook): the plugin that is asked adds nothing to a transaction
and nothing is pushed for it; only what the bottom layer signs is sent.

ONE LIMIT. The plugin library times every wait for an answer at two
minutes, unless your plugin gave the wait another time, and gives it up
where no answer came in that time. Not timed are: a subscription or a live
query after its first item, a wait the host has said is with the person,
and, where the library's own functions make them, the sending of a
transaction and the evidence added to one, a question to the person, a
request to an outside host, a wake, the file chooser and the save dialog.
It gives the wait up at the next thing your plugin is entered for (unless
that is the wait's own answer, come late, or the host's word that the wait
is with the person), and a task of your plugin's own goes on inside that
entry, held as THAT entry is: unheld where it is no read's, and held as a
read where it is one, also a task that began at `login`. Such a task then
stays a read while it goes on at the answers to what it asked as one:
until your plugin is started again, until it goes on at an item of a
subscription, or until the same happens to it in an entry that is no
read's. The same holds with no wait given up where a task of your plugin's
own waits for something your plugin itself announces (the library's
`Signal`): it goes on inside the entry the announcing ran in, and is held
as that entry is.

Stored actions are shown from a call of your page in the dock, not from a
live query of it: a live query is evaluated again whenever what it reads
changes, with nobody asking then.

## 15. A call that this device cannot sign — there

gofractally/psibase#2905. Your plugin's `submit` reaches the signing step
and the account's vault will not sign on this device: it is LOCKED, or it
keeps NO KEY THE NETWORK TAKES for the account (none, or one from before
the key was replaced on another device).

**What your page gets, in the dock and on your own host alike:**

```ts
try {
    await plugin.call("send", args);
} catch (e) {
    // e.source === "host", e.code === "key-needed"
    // e.message: "Not sent. Use your passkey for <account> on this device, then do it again."
    show(e.message);        // as any failure; keep the person's draft
}
```

The answer is the host's own, WHATEVER YOUR PLUGIN MADE OF THE REFUSAL (a
plugin that answers its page as done is not overruled). Nothing was sent
and NOTHING IS SENT AGAIN BY ANYBODY: when the device signs again, the
person's own press does it again. Your page does nothing else for it: it
builds no address, reads nothing out of the sentence, and is not told what
happens next. The supervisor's sentence for plugins (`needs-user: ...`)
no longer reaches a person on this road.

**In the dock, Home takes the person to their passkey and back.** AFTER
your page was answered, the supervisor's host tells the dock (and no page)
on your page's channel: `dock-key-needed`, with which of the two it was and
no account. While somebody is signed in, this device's supervisor is
entered as that account, and YOUR APP IS IN FRONT:

- ONCE FOR AN ACCOUNT IN A TAB, with nobody pressing: the tab goes to the
  network's sign-in page, which has the vault unlocked or the account
  logged in to again with its passkey, and comes back to the dock's own
  address: the same app at the same path, every frame loaded anew.
- AFTER THAT: nobody is taken anywhere. The dock's note is over your app
  ("Your vault is locked on this device." / "This device has no key for
  <account>.") with ONE press, "Use your passkey", which makes the same
  round. Your page under it is not drawn and takes no press.
- "Once" starts again for an account only when the supervisor's host says
  that this device SIGNED a transaction the person made in a page the dock
  carries, while that account is the one signed in. The host says so for
  every such transaction and keeps no count: "once" is held by the dock,
  in each tab.

**On your own host nobody leads.** The same answer; no word is said to
anybody. (An app is used in the dock, gofractally/psibase#2892.)

**Home shows that a transaction went out.** That is ANOTHER WORD, and
"once" above does not hear it. Every frame of the supervisor's that pushes
a transaction under the dock says to the dock's page at the top, as the
transaction is handed to the network: `TRANSACTION_SENT`, with
`background: true` for a background send, and with no app, no account and
nothing of the transaction (`ui/src/host/sent-word.ts`; it is said at the
one seam every push passes, `SIGNED-LOG.md`, "The seam"). It is said for
a send your page asked for, for one made as an account the person acts
as, and for a background send alike. Home pulses its account button for a
second and draws nothing else for it. YOUR PAGE IS TOLD NOTHING and does
nothing for it. What it is and is not:

- The pulse says that a frame under the dock handed a transaction to the
  network. It is said before the request is made: a request that never
  reaches the network has pulsed all the same.
- It is a notice, not a record: a page's own code under the dock that
  makes such a request itself pulses too. The record of what was signed
  is the transaction log (`SIGNED-LOG.md`).
- A send in a tab of its own, or by a page at its own address, has no
  Home on its screen and gives no pulse.

### Before, after, and what a hostile app, site or link can do with it

BEFORE. The frame that signs posted `PSIBASE_SIGN_IN_REQUIRED` to its
parent window with target "*", with the vault's request (`enter`) where it
had one. On the client-plugin channel nobody heard it; in the dock it
landed on Home's page, which took nothing from it. The page showed
"needs-user: ..." and the person had to find their passkey alone.

AFTER. A refused submit posts NOTHING to the parent window; the vault's
request goes with the failure's mark to the host, and from there only on
the dock's channel. (The legacy `sign`, the vault's other calls and the
node's "no session" still post the old message, and the old `Supervisor`
class of common-lib still hears it at the top of an app's own host: they
leave with the old plugins, gofractally/psibase#2585.)

So an app's call can now set off A MOVE OF THE TAB BY THE TRUSTED DOCK.
Three questions, each held by a test with a planted fault:

a. **Straight from the app's call, or only after a press in the dock?**
   By itself ONCE for an account in a tab, and only while somebody is
   signed in, the dock's two keepers agree, and that app is in front.
   After that only by the press in the dock's own note. An app behind
   another takes nobody anywhere and puts nothing over anything.
   (`Home/ui/src/key-round.test.ts`, groups "THE RULE" and "a.")
b. **How often can an app set it off?** Once for an account in a tab. The
   tab keeps EVERY account it was taken for (a list), and an account's
   mark is let go ONLY by the host's word that a transaction was signed on
   this device while that account is the one signed in, so a second move
   with nobody pressing costs the person's passkey and a signed
   transaction in between. A refused or abandoned round never buys
   another; nor does a page load, another app coming to the front,
   another account signed in to in between (taken for A, then for B, then
   A again: the note, and no move), another account signing (that lets go
   its own mark and no other), or anything a page says. The mark is the
   account's, not the app's: a second app does not get a "once" of its
   own. A tab that can keep nothing, or that holds something under the
   mark's name that is no such list and cannot be overwritten, is never
   taken without a press. The host keeps no count of what it said: it
   serves every tab, and says "signed" for every transaction the person
   made in a page the dock carries (never for one sent in the background,
   never to a page the dock does not carry, never where the vault
   refused). (`key-round.test.ts`, groups "THE MARK OF `ONCE`" and "b.";
   what says "signed":
   `Supervisor/ui/src/host/host-key-needed.test.ts`, the last group.)
c. **What does the app's waiting call get?** It was answered `key-needed`
   BEFORE anybody is moved; the round is a top-level move, every frame is
   loaded anew, and no transaction of that call is kept anywhere to be
   sent later. (`host-key-needed.test.ts`: "THEN the dock is told" and
   "NOTHING IS SENT AGAIN BY ITSELF".)

And by who is hostile:

- A HOSTILE APP IN THE DOCK cannot say the word: the dock takes it only
  from the frame the dock itself made, by its window at the supervisor's
  origin, and what a page asks in those words is carried to nobody
  (`key-round.test.ts`, "WHO IS HEARD"; `Home/ui/src/carry.test.ts`). It can
  CAUSE the word only by a call of its own plugin that reaches a signature
  the vault refuses: only on a device that truly cannot sign for the
  dock's account, and a call the dock asks by itself never reaches one
  (section 14). Then, in front, it can cost the person one move to the
  network's own sign-in page per account per tab. It learns nothing by
  it and chooses nothing: the round names no app, the place to come back
  to is the dock's own address with nothing of the word in it, the cause
  goes on only as one of the supervisor's two words (`why`: "locked" or
  "no-key"; the sign-in page then acts on it however long ago the call
  failed, gofractally/psibase#3359), and the vault's request goes on only
  in the form of one, to be read by the vault's own page as before.
- A HOSTILE SITE (a page at its own address, framing the supervisor) is
  led by nobody and told nothing. It no longer receives the vault's
  request from a refused submit.
- A HOSTILE LINK into Home with an app in front (`/@<app>/<path>`) can at
  most make that app's page do what it does when loaded; if that reaches a
  refused signature, the cost is the same one move to the network's own
  sign-in page, which a plain link to that page can already cause. The
  link chooses nothing of where the person comes back to beyond the place
  in Home it already named.

### What this does not do

1. Before the first refusal nobody knows: the control is enabled and
   fails once. (Asking the vault "would you sign as this account now"
   without signing is a new request of the vault.)
2. What the person had typed is gone after the round, unless your app
   keeps its own draft.
3. A send in a role (the dock sends it, for the account acted as) was not
   read for this piece: nothing here is claimed of it.
4. A browser that keeps the supervisor frame's storage apart from the
   sign-in page's: the frame's note for that page may not be seen there.
   The dock's round does not need it: it says the cause in its address,
   and the sign-in page takes the account from its own record, and from
   the frame's note only where it has none
   (`Supervisor/ui/src/sign-in/key-again.ts`). An app's page in a tab of
   its own still does.
5. An app's page at its own address still draws and acts where the app has
   not handed its address to Home (gofractally/psibase#2892).
6. A LIVE QUERY that sends a transaction of its own has no one answer to
   wait for: it ends in its plugin's words as before, and nobody is led.
7. What the person does in the dock's OWN UI (a call the dock makes on its
   own channel with their press behind it, section 14) is answered
   `key-needed` like any call; the dock does not lead for its own.
8. The other places that find the vault locked (sealing, an app's own
   keys, a key ask, a question about a background transaction) give their
   words and no lead.
9. The tab's list of accounts it was taken for holds 16. A tab taken for
   a seventeenth lets the oldest go, and that account could then be taken
   once more with nobody pressing and nothing signed: only after sixteen
   other accounts were each signed in to and taken in the same tab.

## 16. A new account for a visitor: the host's sign-up app — there only

For ONE app: the app this host names as its sign-up app (the member
`invite_service` of the host's sign-up service's `/status`). While NOBODY
IS SIGNED IN and that app's page is the one in front, the dock does four
things for it, and for no other app:

```ts
import { dock, DockEnrollRefused } from "@psibase/common-lib";

// 1. A passkey, a vault and the keys for a new name. The tab leaves.
await dock.enroll({ name, request, resume });   // never resolves; rejects where refused

// 2. On a load of the page: what became of it.
const round = await dock.enrollment();
// { state: "none" }
// { state: "made", name, request, owner, active, words? }
// { state: "sent" | "active", name, request, owner, active }
// { state: "cancelled", name, request, cause, words }

// 3. While it is "made": the app's ONE signed transaction for the new account.
const { status, applied, error } = await dock.submitSigned(bytes);

// 4. For a round a vault was made in: the new account's FIRST TRANSACTION,
//    signed and sent by the network's sign-in page. The tab leaves.
await dock.activate({ request, method, data }); // never resolves; rejects where refused
```

They exist only in the dock: at the app's own address each of the four
rejects with an `Error`.

**Who may ask.** The frame of that one app, while it is in front and
nobody is signed in. WHICH app the host names the dock asks its
Supervisor frame each time: it is never a page's word, and the dock
keeps no answer of it. That the host could not be asked is never "the
host names none".

**`dock.enroll({ name, request, resume })`.** `name`: the new account's
name. `request`: the app's own value for the round, 16 to 128 bytes,
which `enrollment` hands back. `resume`: the path of this app the tab
comes back to, at most 512 characters. One round at a time in a tab: an
`enroll` the dock takes puts its round's record in the place of this
tab's record of an earlier round, whatever became of that one, and the
earlier round is answered in this tab no more. (An earlier round stands
against a new `enroll` only while an `enroll` or an `activate` taken
here has not left, or this tab's signed transaction is on its way:
`busy`.) What the tab does:

1. The dock keeps a record of the request in this tab (the app, the
   name, the app's value, the place, and a random word that names the
   round; no key), has its Supervisor frame leave a note for the
   network's sign-in page, and sends the tab there. `enroll` is answered
   only where it is refused: where the round begins, its promise never
   settles.
2. The sign-in page takes the note, once, and goes on only for a note
   that is this round's (its word, its name and its path, left within
   the last minute). AN ADDRESS NAMES A ROUND AND MAKES NOTHING BY
   ITSELF. For such a note it first ends an outcome it keeps for the
   name that says a vault was made (an earlier round's: limit 2), and
   then sends the visitor to the Vault's page. That page asks the chain
   whether the name is an account's, once, as it loads; then has the
   device make a passkey, and makes the vault and the keys.
3. The tab comes back by the sign-in page, which keeps what became of
   the round for the Supervisor frame (where a vault was made, with the
   new account's two public keys) and sends the tab to the dock, at the
   app's place (`resume`). Nothing of the sign-in page is shown for a
   round, and nobody is signed in by it.

**`dock.enrollment()`.** What became of the round `enroll` began in this
tab. The library keeps nothing, and the dock is asked each time. Nothing
is read but when a page asks: no clock runs for a round. To answer, the
Supervisor frame reads THE CHAIN'S RECORD OF THE NAME ONLY FOR A ROUND
WHOSE FIRST TRANSACTION WAS BEGUN (`activate`, below: the dock marks the
tab's record of the round as it takes one), and then once each time the
dock asks it what became of the round, for an `enrollment` or for a
visitor's `submitSigned`: but not for an answer `cancelled`, nor for
`made` with `words`, which are given without a read. The mark goes,
where the tab's store takes the write, as the dock is told that the
first transaction was not applied (`made` with `words`); and it goes
with the record. From then on the chain is read no more, until
`activate` is taken again.

| `state` | What it says |
|---|---|
| `none` | No round of this app is open in this tab. (Also the answer while somebody is signed in: the new account itself too, once the sign-in page has signed the person in as it.) |
| `made` | A passkey, a vault and the keys exist for `name`. WITHOUT `words`: the tab's record has no mark that a first transaction was begun: none was begun, or the mark went as the dock was told that one was not applied. WITH `words`: one that was begun was not applied, and these are the words it was said in. They come with ONE answer (with a later one too only where a write that lets them go was not taken: the tab's store's, or the Supervisor frame's on what the sign-in page kept: limit 10). EITHER WAY it is answered from what the sign-in page kept of the round, and the chain is not read for it: `made` DOES NOT SAY THAT NO FIRST TRANSACTION OF THE ROUND WAS APPLIED (limit 16). |
| `sent` | The tab's record says that a first transaction was begun, and the chain's record of the name, read for this answer, does not hold the two keys, each as the first of its kind. SAID OF MORE THAN A TRANSACTION ON ITS WAY: limit 9. |
| `active` | The tab's record says that a first transaction was begun, and the chain's record of the name, read for this answer, holds the two keys, each as the first of its kind. Said as often as it is asked, for as long as the round's outcome is kept (see the ends below). |
| `cancelled` | The round ended, and the app is given no account to finish. In nearly every end no vault was made; the ends where one was are named below. `cause` names why, for the app; `words` say it, for the person. SAID ONCE: `none` after it. |

With `made`, `sent` and `active` come `name`, `request` (the bytes the
app gave `enroll`), and `owner` and `active`: the new account's two
PUBLIC keys, each as the chain holds a key (`SubjectPublicKeyInfo`
bytes). No other key reaches the app. With `cancelled` come `name`,
`request`, `cause` and `words`.

**Where `cancelled` is said of a round whose vault WAS made.** These are
all the ends of it in a browser whose storage holds what these pages
left there. (What the sign-in page kept for a round can also be removed
from the browser's storage by something other than these pages: the
Supervisor frame then finds no outcome for the round, and answers
`cancelled` as well.) The cause is `other-keys` in the first of the
ends below, and `not-made` in each of the others:

1. THE SIGN-IN PAGE ENDED THE ROUND AT ITS FIRST TRANSACTION
   (`activate`): the chain holds a record of the name's keys that is
   not the passkey's two, each the first of its kind. The page reads it
   before it has the transaction signed, and has none signed then.
2. A LATER ROUND TOOK THE PLACE OF THIS ROUND'S OUTCOME: a round of any
   name, begun in any tab of this browser, once an outcome of its own
   is kept after this round's (limit 1; LATER BY ITS OUTCOME, whichever
   of the two was begun first, and also where that outcome is the one
   its first transaction ended it with, as in 1); or a round of this
   name, once the sign-in page has taken its note (limit 2).
3. THE NEW PASSKEY'S SESSION COULD NOT BE MADE, or what the tab came
   back with was not whole and this round's (what the passkey unlocked;
   the two keys as the Vault's frame described them; the round's app in
   the tab's own record of the visit): the sign-in page keeps the round
   as one that made no vault.
4. THE VAULT'S PAGE WROTE THE VAULT AND THEN FAILED, in a step of its
   making that comes after the vault's record is written.
5. NO OUTCOME WAS KEPT FOR THE ROUND: the browser refused the sign-in
   page's write, or the tab reached the dock again without the sign-in
   page having taken its return as this round's.

IN EACH OF THE FIVE, where the round's tab asks `activate` and is
refused `no-enrollment`, that code's sentence says of the request that
no account was made for it: a passkey and a vault WERE made for that
request in this tab.

In 2 the setting up was completed, and the dock's sentence for
`not-made`, which says that it was not, is said of it all the same. What
the earlier round made stands there where the later round was for
another name, or was for this name and made nothing. What the earlier
round's tab is answered in 2, by how far its round had come:

| The earlier round | `enrollment` | `submitSigned` | `activate` |
|---|---|---|---|
| `made`, nothing sent | `cancelled`, `not-made`, once; then `none` | refused `not-made` | refused `no-enrollment` |
| a signed transaction of the app's on its way | the send's own answer is taken as it comes (`applied` where the node applied it); the next `enrollment` answers `cancelled`, `not-made` | a further one is refused `not-made` | refused `busy` while it is on its way; then `no-enrollment` |
| a signed transaction of the app's applied: the account exists | `cancelled`, `not-made`, where it answered `made` | refused `not-made`, where it was `in-a-block` | refused `no-enrollment` |
| a first transaction begun (`activate`) and the tab back with nobody signed in, whatever became of that transaction | `cancelled`, `not-made`, where it answered `sent` or `active`; the chain's record is not read for it. Words of one that was not applied, where they were not said yet, are said no more | refused `not-made` | refused `no-enrollment` |

The dock looks at no mark of its own before it answers so: where a
transaction was applied, its sentence for `not-made` is said of an
account that exists, and, where that was the first transaction, of an
account that is under its passkey's two keys. So is its sentence for
`no-enrollment`, to an `activate` that is asked then.

**A visitor's `dock.submitSigned(bytes)`.** The app's one signed
transaction for the new account, sent through the Supervisor frame WITH
NOBODY ASKED AND NO TRUST KEPT: there is no person, and the host's
naming of the app stands in their place. Its sender, method, arguments,
claim and proof are the app's; the node verifies the proof. (While
somebody is signed in the call takes the signed-in road, which this does
not change.) The dock sends the bytes only where all of this holds,
looked at in this order, and refuses with the code beside it where it
does not:

| The condition | Refused with |
|---|---|
| the network has said that nobody is signed in | `not-read` while it has not said who is |
| the app's frame is the one in front | `not-in-front` |
| the app is the one the host names as its sign-up app | `sign-in` for another app, and where the host names none (as any guest's); `not-read` where the host could not be asked |
| this tab holds that app's round, and what became of it is `made`: a vault was made, the round was not ended, and no first transaction begun with `activate` is under way | `not-made`; `not-read` where what became of the round was not said; `in-a-block` where the round is `active` |
| the bytes are one signed transaction of at most 16,384 bytes, with exactly one action, whose service is the app's own account | `bad-transaction` |
| none of this tab's is on its way | `on-its-way` |
| none of this round's was answered as applied | `in-a-block` |

The chain's record of the name is read for this only where a first
transaction was begun for the round (`activate`). For a round with none
begun the dock does not learn from the chain whether a transaction of
the app's was applied: it holds only what the node answered the send in
this tab (the last row).

It resolves with the node's answer as the Supervisor frame gave it:
`status`, `applied`, and `error` where the node refused. It rejects with
an `Error` whose `message` is the dock's sentence and whose `why` is the
code: one of those above, or `not-sent` (the bytes did not leave the
dock's page), or `no-answer` (they were handed on and no answer of the
node came back: the outcome is not known). One the node refused, or one
whose answer never came, may be sent again; once one of this round's was
answered as applied, the dock sends no further one of this round's (a
new `enroll` in the tab begins a round of its own).

Inside the dock the library itself rejects in two places, in its own
words and with no `why`. BEFORE THE DOCK IS ASKED: what is not bytes, is
empty, or is over 16,384 bytes; so through the library `bad-transaction`
is said only of bytes within that bound. AND BY A CLOCK OF ITS OWN, 100 s
from the call: where that ends before the dock answered, the dock may
still send the transaction, or have sent it. `dock.enrollment()` DOES
NOT SAY WHAT BECAME OF IT: the chain's record of the name is read only
for a round whose first transaction was begun (`activate`), and a round
with none begun is answered `made` whether the transaction was applied
or not. A second `submitSigned` meanwhile is not sent beside the first:
it is refused `on-its-way` while the first is on its way, and
`in-a-block` once the first was answered as applied.

**`dock.activate({ request, method, data })`.** The new account's FIRST
TRANSACTION, which the network's sign-in page has signed in the Vault
with the owner key the account's passkey makes, and sends: ONE
transaction of three actions, all sent by the new account.

1. One action of the asking app's own service: `method`, its name, and
   `data`, its packed arguments, carried as they were handed in.
2. The auth service's `setKeys`: the owner key and the key the account's
   devices sign with, and no recovery partner.
3. The accounts service's `setAuthServ`: that auth service becomes the
   account's.

`request`: the bytes the app gave `enroll` for the round, 16 to 128.
`method`: an action's name, by the rule the transaction's sender numbers
one with (Supervisor `ui/src/method-number.ts`). `data`: bytes, at most
1024. The dock takes an `activate` only where all of this holds, looked
at in this order (the codes are in the table below): who may ask, as
above; `request`, `method` and `data` are as just said; no `enroll` and
no `activate` taken in this tab is still leaving, and none of this tab's
signed transactions is on its way; the tab's record is a round of this
app for that very `request`, with no cause waiting to be said. A ROUND
WHOSE FIRST TRANSACTION WAS BEGUN BEFORE IS TAKEN AGAIN: the sign-in
page reads the chain's record before it has a transaction signed (4).
What the tab does:

1. The dock marks the tab's record of the round (a first transaction was
   begun), and reads the mark back. It then has its Supervisor frame
   leave a note for the sign-in page, and sends the tab there, with an
   address that names the round and carries the app, `method` and
   `data`. THE FRAME LEAVES THE NOTE ONLY WHERE IT KEEPS AN OUTCOME THAT
   SAYS A VAULT WAS MADE for the round's word, its name and this app;
   the note carries a digest of the app, `method` and `data`. `activate`
   is answered only where it is refused: where it begins, its promise
   never settles. Where the dock refuses after it wrote the mark, it
   writes the tab's record back as it was. The tab comes back to the
   round's place (`resume`).
2. The sign-in page takes the note, once, and goes on only for a note
   that is this round's (its word, its name and its path, left within
   the last minute) and whose digest is that of what the address
   carries. AN ADDRESS NAMES VALUES AND HAS NOTHING SIGNED FOR THEM BY
   ITSELF. With no such note the tab is sent back, and nothing is
   signed.
3. It asks the Vault for what the passkey unlocked, under the handle
   this tab has of a passkey's last use, which the tab keeps for ten
   minutes. WHERE THE TAB HAS NO SUCH HANDLE, OR THE VAULT HOLDS NOTHING
   UNDER IT ANY MORE, the page asks for the name's passkey by itself,
   once: the visitor goes to the Vault's page and comes back, and the
   page goes on only for the round, the name and the digest the tab
   kept for the way. Where the way back brought nothing (the person
   gave it up, or the passkey could not be used), or the visitor could
   not be sent there, or the Vault's hold is gone again while the page
   is at work on the way back, the page shows one sentence, that the
   name's passkey is needed once more, with one press, which asks
   again. (The words are the sign-in page's: Supervisor
   `ui/src/sign-in/activate-round.ts`, `passkeyNeededWords`.) Nothing
   was sent.
4. It reads the chain's record of the name, as the passkey's guest,
   BEFORE THE TRANSACTION IS SIGNED:
   - no record: the transaction is signed and sent;
   - both keys of this passkey, each the first of its kind: the account
     is under them already. Nothing is signed: the entry (6);
   - any other record: nothing is signed. The round ends (`cancelled`,
     `other-keys`), the Vault is told to forget what the passkey
     unlocked, and the tab is sent back.
5. After the send. IN A BLOCK, or no answer came and the outcome is not
   known: the entry (6). NOT APPLIED (the node refused it; something
   failed before anything left, the read of the record among it; or it
   was turned down twice for its time): the words it was said in are
   set on the outcome the sign-in page keeps for the round, where it
   keeps one that says a vault was made, and the tab is sent back.
   `enrollment` then answers `made` with those `words`. What the
   passkey unlocked stays with the Vault for its own time.
6. THE ENTRY is the sign-in page's own log-in by name. It shows that it
   is at work, makes the passkey's guest login, and reads the record
   ONCE. What follows is by what that read shows:
   - A KEY OF THE PASSKEY'S (the owner key, or the key the account's
     devices sign with), AND THE ACCOUNT IN ITS NORMAL STATE: the
     account is brought to this browser, and the person is signed in
     as the new account. The page shows a screen that greets the
     account by name, and enters the dock at the round's place as it
     does after every log-in. Where that entering fails, the page does
     what it does after any log-in (Supervisor
     `ui/src/sign-in/quiet-entry.ts`, `afterFailedEntry`).
   - A KEY OF THE PASSKEY'S, AND THE ACCOUNT PAUSED OR FROZEN: the dock
     is not entered. The Vault is told to forget what the passkey
     unlocked, and the page goes to its own step for this browser's
     accounts, with the account named to it. The tab is not sent back.
   - NO KEY OF THE PASSKEY'S, OR NO RECORD; or the record could not be
     read, or the guest login could not be made: NO NOTICE IS SHOWN.
     The tab is sent back, nobody was signed in by it, and what the
     passkey unlocked stays with the Vault for its own time. The page
     does not wait and does not read a second time: what became of the
     round is said when the app next asks `enrollment`, as said of
     `enrollment` above.

   Where anything else in the log-in fails, whether or not the account
   was brought to this browser by then, the tab is sent back as well,
   and no notice is shown.

   The log-in tells the Vault's own page that the account is the
   person's choice for the dock ONLY ON THE SIGN-IN PAGE'S OWN RECORD OF
   THIS SIGN-UP: the outcome it keeps for the round's word and name says
   that a vault was made, for the app the address carries, with the two
   keys the step has in hand: the Vault's two for the name under what
   the passkey unlocked, each the first of its kind. THE CHAIN'S RECORD
   IS NOT LOOKED AT FOR THAT. The log-in itself opens on its own read
   of the record, as the first end above says: one key of the
   passkey's is enough for it, and that key need not be the first of
   its kind (the log-in makes the passkey's keys with the numbers the
   record itself holds). With any other outcome, or none, the log-in
   goes on as one nobody pressed for: nothing is refused and nothing is
   said, and the Vault's own page, where the entry goes by it, asks what
   it asks.

THE SEND DOES NOT DEPEND ON THAT OUTCOME: the sign-in page reads it for
the log-in alone (limit 2).

**The codes of a refused `enroll`, `enrollment` or `activate`.** A
`DockEnrollRefused`: `why` is the code (`refused` for one the library
does not know), `message` the dock's sentence.

| `why` | When |
|---|---|
| `not-sign-up-app` | the host names another app as its sign-up app |
| `no-sign-up-app` | the host names none |
| `signed-in` | somebody is signed in (`enroll` and `activate`: `enrollment` answers `none`) |
| `not-in-front` | the app's page is not the one in front |
| `bad-name` | `enroll`: `name` is not a name an account can have |
| `bad-request` | `enroll`, `activate`: `request` is not 16 to 128 bytes |
| `bad-resume` | `enroll`: `resume` is not a path of this app of at most 512 characters |
| `bad-method` | `activate`: `method` is not an action's name by the sender's rule. A name of that form that the app's service does not have is not refused here: the dock does not ask the service which actions it has |
| `bad-data` | `activate`: `data` is not bytes, or is more than 1024 bytes |
| `busy` | an `enroll` or an `activate` taken in this tab has not left yet; for `enroll` and `activate`, also while this tab's signed transaction is on its way |
| `no-enrollment` | `activate`: this tab has no round that a first transaction can be begun for. Its record is none, another app's, one whose cause waits to be said, or one of another `request` than the app hands in; or the Supervisor frame says that it leaves no note: it leaves one only where it keeps an outcome that says a vault was made for the round's word, its name and this app. ITS SENTENCE IS SAID OF A ROUND WHOSE VAULT WAS MADE TOO: in each of the ends named under the states above the frame keeps no such outcome |
| `not-read` | it could not be checked: ONE CODE WITH FOUR SENTENCES |

`not-read` comes with one of four sentences, and the code does not say
which. One says that asking again is the way on: the network has not
said yet who is signed in, or the Supervisor frame gave nothing that is
an answer. One gives no advice: the frame says that the host was not
asked which app it names, or what became of a round was not said. One,
`enroll`'s, says that nothing could be saved and that no passkey was
made: the tab did not keep the round's record, or the frame's note was
not left; the tab has not left then, and no passkey was asked for. One,
`activate`'s, says that nothing could be saved, and nothing of a
passkey: the tab did not keep the mark on the round's record, or the
frame says that nothing stood against its note but the note's write,
which failed; the tab has not left then.

**The seven causes of `cancelled`** (`DockEnrollCause`). A CAUSE IS NOT A
REFUSAL'S `why`: `not-read` and `not-made` name refusals too, and stand
for other things there. A cause the library does not know reaches the
app as `not-made`, with the dock's words.

| `cause` | What it stands for |
|---|---|
| `taken` | the chain says that the name is an account's |
| `held` | this browser already holds the name as an account's: a vault of it that is not one a sign-up left unfinished, or, with no vault, a signing key kept for the name. Looked at before the device is asked for a passkey; said after it too, where a vault of the name was found at the making all the same |
| `not-read` | the chain did not say whether the name is an account's; the device was not asked for a passkey |
| `no-secret` | the device made a passkey that cannot give the secret the keys are made from; it stays on the device and opens nothing |
| `not-made` | everything else, among it: the person gave the passkey up; the network cannot check a new account's key, or did not answer the Vault's page that asked it; the making failed; the tab came back with no outcome; the new passkey's session could not be made, where the passkey and a vault that is not yet an account's are left in this browser; a later round took the place of this round's outcome. IN SOME OF THESE A VAULT WAS MADE: the ends named under the states above |
| `kept-apart` | nobody took the note, and the Supervisor frame's storage has no mark of a page of its origin: two ends (next) |
| `other-keys` | a vault was made, and the sign-in page ended the round at the new account's first transaction (`activate`): the chain holds a record of the name's keys that is not the passkey's two, each the first of its kind |

**`kept-apart` stands for two ends, and no advice goes with it.** The
Supervisor frame says it where no outcome was kept for the round, the
note it left is still there, and its storage has no mark of a page of
its own origin. That is so where the browser keeps a frame's storage
apart from its origin's pages, so that the sign-in page could not find
the note. It is also so where the sign-in page never came to take the
note (the person went back, or stopped, before it did) and no page of
that origin has left its mark yet. The frame cannot tell the two apart.
In both, nothing was made for the round. Asking again mends the second
and not the first, so the dock's sentence gives no advice, AND AN APP
ADDS NONE OF ITS OWN.

**The sentences are the dock's, in one table.** Every sentence the dock
gives with these four (a refusal's `message`, a cancelled round's
`words`) is in ONE table: Home `ui/src/enroll.ts`, `SAID`, which also
says what each row stands for. They are not copied here. AN APP SHOWS
THE SENTENCE IT WAS GIVEN AND WRITES NONE OF ITS OWN BY A CODE: a code
stands for more than one end, and the sentence is written for all of
them. A code is for what the page does next; the words are for the
person.

THE `words` THAT COME WITH `made` ARE NOT THE DOCK'S, and are in no
table: they are the words a first transaction was not applied in, as
the sign-in page caught them: the node's own, of a refusal, or those of
whatever else failed on that page. THEY ARE HANDED ON AS THEY CAME,
WITH NO BOUND ON THEIR LENGTH AND NOT LOOKED INTO: by the sign-in page,
the Supervisor frame, the dock and the library alike. AN APP SHOWS THEM
AS TEXT AND AS NOTHING ELSE.

### What this does not do

1. ONE NOTE AND ONE OUTCOME ARE KEPT PER BROWSER. The sign-in page
   keeps one outcome for the Supervisor frame, and what a later round
   writes takes the place of an earlier round's, whichever tab began
   it. A round whose vault was made is answered `cancelled`, `not-made`,
   once another round of the same browser has been brought to an
   outcome; a round that made no vault and was not told why yet is then
   told `not-made` in place of its cause. Where the later round was for
   another name, the first round's passkey and vault stand all the same.
   THE FRAME'S NOTE IS ONE TOO: where a second tab's `enroll` is taken
   before the first tab's sign-in page has taken the first note, the
   second note lies in its place. Each sign-in page takes what lies
   there, once: at most one of the two rounds goes on, and a round that
   does not is answered `cancelled`, `not-made`. A FIRST TRANSACTION'S
   NOTE (`activate`) IS THAT ONE NOTE TOO: where another begin's note
   lies in its place when the sign-in page comes to take it, nothing is
   signed for the round, and the tab is sent back.
2. A SECOND ROUND FOR THE SAME NAME. Each tab's record is its own, so a
   second tab can begin a round for a name while the first tab's round
   for it is open. An unfinished vault of the name is not held against
   the second: the Vault's page starts it again, with another passkey
   and other keys than the first tab was given. THE DOCK DOES ONE THING
   ABOUT IT: once the sign-in page has taken the second round's note,
   and before it sends the visitor to the Vault's page, it ends an
   outcome kept for the name that says a vault was made. The first
   tab's next question is then answered `cancelled`, `not-made`: so too
   where the second round then makes nothing and the first round's
   passkey and vault still stand, and so too where the first tab's
   record says that a first transaction was begun (the chain's record
   is not read for a round that has no outcome). (A `cancelled` outcome
   is not ended so, whatever its cause: its round is still told its
   cause, until a later round's outcome takes its place as limit 1
   says.)
   THAT REACHES ONLY A FIRST ROUND WHOSE OUTCOME WAS ALREADY KEPT when
   the second round's note is taken. It does not reach:
   - BOTH TABS AT THE VAULT'S PAGE AT ONCE. The second round's note was
     taken while nothing was kept for the name, so nothing is ended. The
     first tab comes back, its outcome is kept, and it is answered
     `made`: its transaction can be sent and applied. The Vault's page
     asks the chain whether the name is an account's ONCE, AS IT LOADS,
     before the device is asked for a passkey, and not again when the
     device is asked or after it. So a second tab whose page loaded
     before the account existed goes on, and a passkey it then has made
     takes the place of the first (in the Vault's own words: a passkey
     made for a name takes the place of the one a passkey manager keeps
     for that name). Where the first tab's transaction was applied and
     made the account, it then stands on the chain with the keys the
     first tab was given, and the second tab, back with a vault made, is
     answered `made` with two keys the chain's record of the name does
     not hold.
     Once the second tab is back with its outcome, the first is answered
     as limit 1 says.
   - A TRANSACTION ALREADY ON ITS WAY. One the first tab sent before
     the second round's note was taken is not stopped; where the second
     tab's Vault page loads before it is applied, what follows is as in
     the point above.
   - A FIRST TRANSACTION THE SIGN-IN PAGE HAD TAKEN UP (`activate`).
     That page reads the round's outcome for its log-in alone: whether
     it has the transaction signed does not depend on it. Where it had
     taken the first round's note, or is on its way back from the
     Vault's page for that round, when the outcome is ended, THE FIRST
     TRANSACTION IS STILL SIGNED AND SENT where the chain holds no
     record of the name (step 4 of `activate`), with the owner key of
     what the passkey unlocked in the first tab. Where the chain applies
     it, the account is under that passkey's two keys. The first tab,
     where it comes back with nobody signed in, is answered `cancelled`,
     `not-made` all the same: also where its account was made and its
     first transaction applied. And where the transaction was not
     applied, the words it was said in are written nowhere and reach
     nobody.
3. A NAVIGATION THE PERSON STOPS. Where `enroll` was taken and the tab
   then does not leave, the dock goes on holding that an `enroll` has
   not left: `enroll` and `enrollment` are refused `busy`, and
   `submitSigned` `not-made`, until the dock's page is loaded anew. (It
   lets go as well where the browser shows the page again from a copy
   it kept, after the tab left and came back.) Where the tab never
   left, the round is still there after the load, its note left and not
   taken: `enrollment` answers `cancelled`, with `kept-apart` or
   `not-made`. THE SAME HOLDS FOR AN `activate` THAT WAS TAKEN, and
   `activate` is refused `busy` with the other two. Where the tab never
   left after an `activate`, the round is there after the load with its
   mark: `enrollment` is answered from the chain's record (`sent`,
   where it does not hold the two keys: limit 9).
4. "TAKEN" IS SAID TO THE ACCOUNT'S OWN HOLDER TOO. An `enroll` for a
   name that is an account's ends `cancelled`, `taken`, whoever holds
   the account: also for the account this very browser has just made,
   where the app asks `enroll` for it again. Its sentence speaks of
   another name.
5. THE `not-read` WITHOUT ADVICE STANDS FOR TWO PAIRS OF ENDS. The host
   was not asked which app it names: its sign-up service did not answer
   this time, which asking again mends, or the host has no sign-up
   service, which it does not. What became of a round was not said (of
   a round whose first transaction was begun: the chain's record is
   read for no other): the node did not answer this time, which asking
   again mends, or this browser's session for the new passkey has run
   out, which it does not.
   The dock cannot tell the ends of a pair apart.
6. STORAGE KEPT WHOLLY APART ENDS THE ROUND BEFORE ANY PASSKEY. Where a
   browser keeps a framed origin's storage apart from that origin's own
   pages, the sign-in page finds no note: it has nothing made and sends
   the tab back, and `enrollment` answers `cancelled`, `kept-apart`. No
   passkey is asked for. (Where only the databases are kept apart the
   round goes on: the note, the outcome and the two keys cross in no
   database.) NO FIRST TRANSACTION IS BEGUN THERE EITHER: the round
   ended before there was a vault, and `activate` is refused
   `no-enrollment`.
7. A FRAGMENT IN `resume`. The dock gives the sign-in page the place
   without its fragment (an address is sent to the host) and keeps the
   fragment in this tab, to put it back when the tab is at that place
   again. It is kept for ten minutes, and only while the app's own
   address at that place keeps it until the tab leaves: where a page
   says its address at that place without the fragment, or with
   another, between the dock's keeping of it and the tab's leaving, the
   kept one is taken out or replaced. AT `activate` the place is the
   round's, and the fragment kept is the one the tab's address has when
   `activate` is asked, where the tab is at that place then; anywhere
   else the place is kept with none.
8. A SIGNED-IN PERSON ON THE SUBMIT ROAD IS TOLD `not-in-front`. Where
   somebody signs in while a visitor's `submitSigned` is being checked,
   it is refused with `not-in-front` and that code's sentence, which is
   not what happened.
9. `sent` IS SAID OF MORE THAN A TRANSACTION ON ITS WAY. It says two
   things only: the tab's record has the mark that a first transaction
   was begun, and the chain's record of the name does not hold the two
   keys. That is also so where nothing was sent (the tab did not leave
   after `activate`; the sign-in page found no note that is the
   round's; the passkey was not used), where one was sent and no answer
   came, where one was not applied and its words were not kept or were
   lost (limit 10), and where the chain holds another record of the
   name. The mark also stands where the dock refused an `activate`
   after it wrote the mark and the tab's store did not take the write
   that puts the record back.
10. THE WORDS OF A FIRST TRANSACTION THAT WAS NOT APPLIED ARE SAID
    ONCE, AND CAN BE LOST, OR SAID AGAIN. The Supervisor frame takes
    them off the outcome as it answers the dock. WHERE THE BROWSER DOES
    NOT TAKE THAT WRITE, they stay on the outcome, and the frame says
    them again when it is next asked what became of the round. Where
    the write is taken and the frame's answer does not reach
    the dock's page, they are said to nobody, and the round is answered
    from the chain's record from then on (`sent`, where it does not
    hold the two keys). Where the app was not told when the frame said
    them, they wait in the tab's record for its next `enrollment`; an
    `activate` the dock takes before that lets them go unsaid. Where
    the tab's store does not take the write that lets them go, they
    come with the next answer too. And where the sign-in page keeps no
    outcome that says a vault was made for the round (limits 1 and 2),
    they are written nowhere.
11. ONCE THE NEW ACCOUNT IS SIGNED IN, THE APP IS TOLD `none`, AND IS
    FRAMED ONLY BY THE DOCK'S RULE FOR EVERY APP. Where the entry
    signs the person in and enters the dock (step 6 of `activate`),
    the tab is at the round's place signed in as the new account.
    From then on `enrollment` answers `none`,
    never `active`, and `enroll` and `activate` are refused
    `signed-in`. The dock frames an app for a signed-in account by one
    rule (Home `ui/src/arrive.ts`, `mayFrame`). For an app that is
    neither one of the dock's own two nor an auth service of the
    accounts in use, that is only where the account's list has the app
    (an account with no list of its own has the network's starting
    list), or the app is one of the network's own pages
    (`isNetworksOwn`). Otherwise nothing of the sign-up app is loaded
    for the new account. For an app the App Store lists, the dock
    shows the store's page of it once the store has answered, with its
    line over it and two presses: one that adds the app to the
    account's list, and one that does not.
12. NO RECOVERY PARTNER, AND NO APP IN THE ACCOUNT'S LIST. The first
    transaction sets the account's two keys and names no recovery
    partner. Nothing the dock or the sign-in page does for a round adds
    the sign-up app, or any app, to the account's list.
13. NOTHING HERE PAYS FOR THE FIRST TRANSACTION, AND THE DOCK DOES NOT
    ASK WHETHER THE NAME IS AN ACCOUNT. All three actions are sent by
    the new account. Neither the dock nor the sign-in page gives the
    account anything to pay for it with. And the dock takes `activate`
    without asking the chain anything about the name. What the node
    answers a transaction it does not apply comes back as step 5 of
    `activate` says: `made`, with the node's words.
14. A NOTE THAT IS LEFT AND NOT FOLLOWED. Where the frame has left its
    note and the dock then refuses (somebody signed in, or the app's
    page was not in front any more, while the frame's answer was
    awaited), the tab stays, and THE FRAME'S NOTE IS NOT TAKEN BACK. It
    lies until another begin's note takes its place, or a sign-in page
    at an address that names a round takes it, or the frame is asked
    what became of a round of its word that has no outcome. It is
    handed on only within a minute of its leaving, and only to a page
    whose address names its round. So at `enroll` as at `activate`.
15. WHICH PASSKEY IS IN HAND IS NOT HELD AGAINST THE ROUND'S KEYS BEFORE
    THE TRANSACTION IS SIGNED. The sign-in page works with what the
    Vault holds under this tab's handle of a passkey's last use, or,
    where that hold is gone, with whichever passkey the person uses on
    the Vault's page, which is told the name and not which passkey.
    The chain's record is compared with THAT passkey's two keys for the
    name, each the first of its kind (step 4 of `activate`). The two
    keys the round's outcome names are looked at only after that, for
    the log-in's choice (step 6). Where the passkey in hand is not the
    one the round made:
    - WITH NO RECORD ON THE CHAIN, the first transaction is signed with
      that passkey's owner key, and names its two keys. Whether the
      chain applies it is for the auth service the account is under
      until then to say.
    - WHERE THE CHAIN HOLDS THE ROUND'S OWN TWO KEYS, the round is ended
      `cancelled`, `other-keys`, and the dock's sentence for that cause
      is then said of an account that is made and is the person's.
16. A SECOND FIRST TRANSACTION CAN BE SIGNED FOR ONE ROUND, AND `made`
    CAN THEN BE SAID OF AN ACCOUNT THAT IS UNDER ITS TWO KEYS. An
    `activate` is taken again for a round whose first transaction was
    begun, and the sign-in page has one signed wherever its read shows
    no record of the name: also while an earlier one, whose answer did
    not come, can still be applied. THE CHAIN APPLIES AT MOST ONE OF
    THE TWO: each carries `setKeys`, which the auth service refuses for
    an account that already uses it, as the account does once one of
    the two was applied; and a transaction one of whose actions is
    refused is not applied. Where the earlier one is applied and the
    later one is refused, the later one's words are set on the outcome
    the sign-in page keeps for the round, where it keeps one that says
    a vault was made, and the app is answered `made` with those
    `words`, of an account that is under its two keys. The mark goes
    with that answer, where the tab's store takes the write: `made` is
    answered from then on, and the chain is not read for it. The next
    `activate`, with the round's own passkey in hand, finds the two
    keys on the chain: nothing is signed, and it goes on to the entry
    (step 4).

## Rules that do not change

- A plugin that is only asked something (the dock's own questions, and the
  roles hook's) has nothing signed, no key of the person's used, no outside
  host reached and nobody shown anything: it may only read (section 14).
- A page reaches its own app's plugin and no other.
- What this device could not sign is sent again by nobody: the person does
  it again; and only the dock takes anybody to their passkey (section 15).
- No page of an app holds a token or sets a session.
- Nobody but the owning app asks about its actions: the dock shows whose
  page is speaking and switches; it never draws the question.
