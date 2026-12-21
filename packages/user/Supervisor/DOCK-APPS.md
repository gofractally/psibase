# An app's page in the dock: what to build against

gofractally/psibase#2444, gofractally/psibase#2892. For the builders of app
pages (wallet, bridge). AN APP IS USED IN HOME, NEVER AT ITS OWN ADDRESS: a
page runs in a frame of `home.<network>`; at the top of a tab at its own host
it hands the tab to Home and does nothing else (the next section). Everything
below is in common-lib (`@psibase/common-lib`); an app adds no message code of
its own.

Every part below is on `claude/home-dock`.

## Used in Home, never at its own address

```ts
import { onlyInHome } from "@psibase/common-lib"; // or "/common/common-lib.js", or "…/account"

const start = () => {
    // the plugin, the account, the first picture
};
if (!onlyInHome()) start();
```

`onlyInHome()` is the first thing a page's entry does, before it draws, asks
or frames anything. At the top of a tab on `<app>.<network>` it puts
`home.<network>/@<app><path>?<query>#<fragment>` in place of the page (the same
place, in Home) and answers `true`: the page is leaving and starts NOTHING. No
plugin, no account, no key, no frame of the supervisor's, no "Sign in". It
answers `false`, and the page starts, in a frame, on a host with no network
above it (a developer's `localhost`: there is no Home for it) and on Home's
own page.

- Nothing may start before the question. A plugin made at the top level of an
  imported file is made before the entry's first line: make it when it is
  first asked for (`Profiles/ui/src/plugin-live.ts`, `livePlugin()`).
- A site with no build asks in a first script of its own, which loads the
  page's script only on `false` (`UnionVote/site/entry.js`).
- A page that is the body of one of Home's windows, and no place in the app
  (a plugin's question, `ask.html`; an approval sheet, `approve.html`, section
  6), starts only in a frame. At the top of a tab it draws nothing, and the
  tab goes to Home with the app's FRONT page: no request, no account and
  nothing after `#` is carried (`UnionVote/site/ask-entry.js`; the approval
  sheets of Profiles, Contacts and Files, each `ui/src/approve.ts`, of
  Relay, `Relay/ui/src/main.tsx`, and of the Wallet,
  `Tokens/ui/src/approve/main.ts`). It does not ask `onlyInHome()`, which
  would open the sheet as a place in the app.
- Its test runs the entry as a browser does at load, with a played window
  (`packages/entry-at-load.mjs`): at its own address nothing started and the
  tab sent to exactly that address; framed, it starts. No test reads the
  entry's text.

**THE PAGES THAT KEEP AN ADDRESS OF THEIR OWN.** This is the one list. A page
that is not on it hands over.

| Page | Why it is at its own address |
|---|---|
| Home `index.html`, `ways.html` | Home itself, and "Ways to use this network" beside it (for anyone; holds no session). |
| Home `opener.html` | A frame of Home's own page: it opens the window of another network (section 7) and shows nothing. |
| Home `launcher-mock.html` | A mock on sample data (`yarn mock`). Not in the build. |
| Supervisor `sign-in.html`, `switch.html` | The network's sign-in round and the page between two accounts: where a person is sent to use a passkey. Home frames `sign-in.html` as "Account & keys". |
| Supervisor `cli-login.html` | Signs a terminal in: the link a terminal shows names it. |
| Supervisor `prompt.html` | The old plugin prompt: the top of the tab, around the asked app's `/plugin/web/prompt/<name>`. |
| Supervisor `index.html`, `host.html`, `arrive.html`, `outside.html`, `signed-in.html` | Frames that draw nothing: the supervisor under a page, the host, the arriving frame, the one page that contacts hosts outside the network, the front page's "signed in?". |
| Supervisor `password-field-test.html`, `name-field-test.html` | Test pages: a person opens them by hand in a real browser to see what its password manager does. No walk and no tool opens them. |
| Vault `index.html`, `passkey.html`, `grant.html`, `cli-login.html` | The key ceremonies. At the Vault's own address by design: the passkey belongs to that origin, and these pages refuse to be framed. |
| Vault `frame.html`, `enter.html` | Frames with no page: the vault as the supervisor reaches it. |
| Www `index.html`, `signing.html` | The network's front page and its case files: the same for everyone, static, no session. |
| Invite `/i/<id>` (`Invite/ui/src/accept.ts`) | An invitation's page: for somebody who has no account yet, at the top of the tab and never in a frame. (Invite's own page hands over.) |
| Bridge `check.html`, Relay `offer.html` | Windows for ANOTHER network (section 7): the other network's Home opens them, and nothing but that Home may ask them (commit 9eebdadaab); they run as the person signed in on this one. |
| Permissions `index.html` and its `plugin/web/prompt/permissions` | The first says only that nothing is used there; the second is the body of the old plugin prompt, framed by the supervisor's `prompt.html`. |
| Identity `index.html` | A drawing of sample data: no plugin, no account, no key. |
| `x-admin`, `x-proxy`, `x-signup` (and its `ready.html`) | A node's own services, answered by the node itself: not apps of the network, and Home frames none of them. |
| The plugin tester (`CommonApi/common/packages/plugin-tester/ui`) | A legacy tool with a sign-in bar of its own at an app's address (`LoginBar`, on the old `Supervisor` class). Not changed here: it leaves with gofractally/psibase#2585. |
| TEMPORARY: Config, Escrow, Evaluations, Workshop (each `ui/src/main.tsx`) | Legacy page: it cannot ask for permission inside Home; handed over when rewritten on the client plugin. (Its supervisor sends the page's own frame to the prompt, which refuses to be framed: seen in Escrow's walk. Commit d6a56476eb took the hand-over out of the four again. Config and Escrow can be framed by Home; Evaluations and Workshop have no `_csp` of their own, so Home shows a link that opens them at their own address.) |

**A REDIRECT MADE BY THE HOST.** Should the node itself ever answer an app's
address with a redirect to Home, in place of each page's `onlyInHome()`, it
must leave out every page on this list, the TEMPORARY row included for as
long as it stands: a page on the list that is answered with Home is a page
nobody can reach.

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

In the dock the library sends the call to the dock, which carries it to the
network's one supervisor. An app's page makes no supervisor frame of its own:
at its own address it has handed the tab to Home before this line is reached.
(Only a page that keeps an address of its own, the list above, is given a
supervisor's frame under it by the library.)

**In the dock your own host has no session for the account** (2026-12-10: the
dock's session serves every app in it, and nobody is "opened as" the account
at your host any more; Home's README, decision 2). Your page's files are
served to the dock's frame AS NOBODY, and so is everything your page fetches
from its own host: `/common/whoami` there says `null`, and a query of your
own service made with `fetch` is answered as to anybody. So what is the
account's own comes through your plugin, which the supervisor calls as the
dock's account. A page that fetches with its own host's session shows a
signed-out page in the dock (or, where that host still holds a session from
the time apps were entered at their own address, another account's data
under the dock's name: do not do it).

A page that still calls the legacy supervisor directly (`getSupervisor()`:
Favor) does work in the dock, in browsers that list a frame's ancestors
(Chromium, Safari): the legacy frame under your page enters your app as the
dock's account itself, before it serves the page (Supervisor
`ui/src/supervisor.ts`, `seedFromDock`). That record is the device's, at your
app's host; nothing uses it at your app's own address, where the page hands
the tab to Home. In Firefox such a page is not served in the dock at all.
Move to `clientPlugin()`.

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
10 pt label, each tab at least 44 x 44 pt). There is no header to keep for
your own address: the page is not drawn there. What is left of a header of
your own is for a host with no network above it (a developer's: no Home, so
`onlyInHome()` answers false and `ownsTab()` true): mark it `data-dock-hide`;
a style can use `html[data-dock]`. Forum is the example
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
  invite's accept page; it is on the list above): `dock.leave(href)`, or a link to it with
  `target="_top"`. The frame cannot move the tab (its sandbox); the dock
  does, for the app in front, to that app's own host only.

## 5. Asking another app for something (the asking side) — there

Call your own plugin as usual; your plugin asks the other app's plugin.

There is nothing to handle. If the person has to decide, the dock shows the
OWNING app's approval page on top of yours, and your call is answered when
they have decided: with the result, or with the owning app's "declined". Your
page stays loaded; keep no draft for this.

NO PAGE IS SENT TO ANOTHER APP'S APPROVAL PAGE. The trip a page at its own
address made there and back (the refusal's hop, `proceed`, the host's `go`)
is removed with the rule above: the host offers none (commit 625d6b193e), and
the library has no `proceed` and hears no `go` (commit 612269e2e2;
`common-lib/test/needs-user.test.mjs` holds what a page gets).

A call can still fail with WORDS FOR THE PERSON, a failure that begins
`needs-user: `:

- the supervisor's signing step, where the account's vault is locked or this
  browser keeps no key for the account ("Use your passkey to unlock it, then
  try again."): in Home too;
- another app's question that the person put off in Home ("Not now"): the
  owning plugin's refusal is the answer, and the same press asks again;
- another app's question, on a page Home does not carry (a page of the list
  above, the terminal page): it is not shown, and the owning plugin's refusal
  is the answer at once.

```ts
try {
    await plugin.call("buy", args);
} catch (e) {
    const need = needsUser(e);          // { sentence }, or null for any other failure; from "@psibase/common-lib"
    if (!need) throw e;
    // show need.sentence where the person pressed. It leads nowhere.
}
```

(`Supervisor/ui/src/host/host-sign-in-again.test.ts` holds what the page is
answered.)

FOR THE FIRST OF THESE, HOME TAKES THE PERSON TO THEIR PASSKEY ITSELF, AND
BACK (gofractally/psibase#2905). Your page does nothing for it: it is
answered the sentence as above, hears nothing more, and is loaded anew at the
same place when they come back; what they were doing was not sent, and the
same press does it again. What happens above your page:

- The supervisor's frame tells the page above it that this device cannot act
  for the account (`PSIBASE_SIGN_IN_REQUIRED`): the vault is locked, it keeps
  no key the network takes, or the node refused the frame for want of a
  session. It says so for each failure. It does NOT say so for a transaction
  sent in the background: nobody pressed for that one.
- Home hears it only from the frame Home itself made, by its window and the
  supervisor's origin; from an app's frame it leads nowhere. With an app in
  front, Home takes the tab to the sign-in page's round for this and back to
  the same app and path. At Home's own page nobody is taken anywhere.
- One round at a time, and once for a place unless the person pressed: back
  at the place it led from, within ten minutes, Home leads again only where
  the browser says the person pressed something a moment ago. What a page
  asks by itself as it loads cannot send the tab round and round.

(`Home/ui/src/sign-in-again.ts` is the rule, `sign-in-again.test.ts` beside
it holds it; `Supervisor/ui/src/sign-in-required.test.ts` holds what the
frame says.)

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
  request is decided (`host::dismiss`); the dock takes the frame away and the
  asker's call goes on.
- It is the body of the dock's window and not a place in your app: it starts
  only in a frame. At the top of a tab it draws nothing and the tab goes to
  Home with your app's front page. It has nothing to press but the answer: no
  sign-in, no choice of account, no link out. Profile's is the example
  (`Profiles/ui/src/approve.ts`; `approve-entry.test.ts` and `approve.test.ts`
  hold it). The entry ends on these two lines:

  ```ts
  if (window.top !== window) start();
  else if (dockOrigin(window.location)) window.location.replace(appAddressInDock("/", "", window.location));
  ```

  (On a host with no network above it there is no Home: nothing starts and
  the tab stays.) Contacts', Files' and the Wallet's end the same way, and
  Relay's, whose sheet is its app's entry, has the two lines for the sheet's
  path and `onlyInHome()` for every other (`approve-entry.test.ts` of
  Contacts and of Files, the Wallet's `approve/entry.test.ts`, Relay's
  `main.test.ts`). What the Wallet's sheet still holds for the top of a tab
  (`lib/host.ts` `leaveTo`, its focus listener) is reached by nothing now and
  goes in a clean-up of its own.
- WHERE HOME FRAMES IT: `Home/ui/src/main.ts` `ask` makes the frame and gives
  it `https://<owning app>.<network>/approve.html?request=<id>&user=<account>`.
  A frame is not the top of the tab, so the sheet starts there.
- `host::dismiss_to(request, asker, back)` is still taken and answered by the
  host, and does nothing: nobody is sent back anywhere. It served the trip
  from a page at its own address, which is gone; a plugin need not call it.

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
- **Outside the dock** (a host with no network above it: a developer's) the
  library opens the window at once, so the call must be made inside the click
  handler. An app's page on a network is never there.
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
- **It checks `event.origin` on every message**: on a network every message
  arrives from `home.<network>` (the dock, whichever app asked). The asking
  app's own host was a second origin, for the app on a page of its own; an app
  is not used there any more, and nothing arrives from it.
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

Opened by a page itself, the window can send that page away in both browsers
(an app's page on a network no longer opens one itself: it is in the dock).
So the frame removes the risk in Chromium and not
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
without a reload.

**The dock loads every page of the frame.** A framed page does not load
another address in its own frame. The library sees to it for a plain link to
another page of the app (a press the page did not handle itself) and for a
route the dock names on a page without `onRoute`: it asks the dock, which
loads the page in the frame. Where the page's own script would call
`location.assign` for a page of the app, call `dock.go(href)`: outside the
dock it is `location.assign`; in the dock it asks the dock and, if the dock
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
shown once at the fixed path `/welcome.html?inviter=<account>&invite=<id>`
(both are left out where the dock knows no inviter). Home's README, decision
21, has the list and the reasons. For such a page:

- It is an ordinary page of the app in the dock (sections 1 to 4): one
  question, its buttons, no header, Apple's sizes on a phone. It acts
  through its own plugin as the account.
- WHEN IT IS DONE, whatever the person chose, it asks the dock for Home:
  `dock.open(dock.app)`. The dock goes on to the next step, or shows its
  landing page. It tells the dock no answer.
- At the app's own address it hands the tab to Home, as every page of the
  app does (`onlyInHome()` first: Profile's `src/welcome.ts`).
- It offers nothing twice (what was already done is said, with "Continue").
- THE INVITER'S NAME IN THE ADDRESS IS A CLAIM. Before the page names an
  inviter it reads the invite's record (`giftInvite(id)` of the invite
  service, asked through the page's own host: `ui/src/invited.ts`, the same
  few lines in each app) and holds to it only if that invite was used, made
  the signed-in account, and was paid for by the account named. (The record
  names the account an invite made to its inviter alone; the page asks
  whether the invite made its own account by name, `made(id, account)`.) Otherwise
  it names nobody. Nothing is done without a press, and no figure is shown
  that was not read from the chain.

Profile, Contacts and Favor are the examples (`<App>/ui/welcome.html`,
`src/welcome.ts`).

## 10. The user's preferences, and no header of your own — there

**The user's preferences.** A person chooses how the network looks for them
in the dock's Settings (the account panel, "Settings", "Appearance": Dark,
Auto or Light; Auto is what the device prefers, live). It is THEIR
preference, per account, and EVERY PAGE OF THE NETWORK IS EXPECTED TO HONOUR
IT, in the dock and on a page that keeps an address of its own. `appearance` is the first key of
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
person's scheme on a page that keeps an address of its own too. In the dock a frame is not shown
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
which is how a page that keeps an address of its own has them before it draws, and it
says its account's to each page under the bar (its hello, and a
`preferences` message), which is what a page in the dock goes by. An app
does not set them (`keepPreferences` is the dock's): the one place a person
chooses is the dock's Settings. Nothing is kept there that matters to
anybody's safety, because any page of the network can write that cookie.
`takeDockPreferences()` is for a page the dock frames that keeps its own
words with the dock (the sign-in page).

**No header.** The dock's bar already says which app this is and who is
signed in. An app's page is in the dock's frame and draws no strip of its own across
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
   IN THE TERMINAL (`clpsi`) the same two calls are the host calls
   `app_seal(name, bytes)` / `app_open(name, sealed)` of a view or a
   plugin. They are made to clpsi, THE CLI SUPERVISOR; its broker stamps
   the app of the module that asked (no argument names one; a request
   whose chain of calls is not that app's own is refused), and the cli
   supervisor asks the terminal's vault process, which seals and opens
   with the same key, bound text and wrapping as the browser's vault
   (`rust/psibase_vault/src/sealing.rs`). No key goes into a module.
   WHO MAY ASK `as` ANOTHER APP, everywhere: only the dock, and only as
   `home`. On the web the dock's frame asks as `home`; in the terminal
   clpsi's own shell (its Settings) is the dock, and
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
   page that keeps an address of its own has no cookie: THE SUPERVISOR'S FRAME under that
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
action, no block, nothing stored. It exists only in the dock: outside it (a page that keeps an address of its own, a
developer's host) every call rejects with `PeerError` code `not-in-dock`.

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
  `unavailable`, `signed-out`, `bad-arguments`, and those above.
- **Who is let through is the receiving account's dock's decision**: its contacts, and answers to what its own
  page of your app just sent that account; from anybody else three messages an hour (a "request") and no more.
  `isPresent` is `true` only from the dock of an account that has the asker in ITS contacts; otherwise `false`
  after a few seconds, the same as for an account that is away.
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

HOW TO ASK. One helper:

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
- OUTSIDE THE DOCK (a page that keeps an address of its own, a developer's
  host) the same calls answer by the document's own visibility. Write the one
  code path.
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
  return. (This line is the library's documented way, not something a test
  here runs. Pages that Home frames and that have a `refetchInterval`
  without it: the Bitcoin app, used in Home like every app
  (`apps/bitcoin/site/src/hooks/use-wallet.tsx`, `src/pages/relay.tsx`),
  Explorer and Escrow (each under `ui/src`). They need it.)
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
  every `vault_*` call, and an answer to a key ask (`key_answer`).
- NO OUTSIDE HOST IS REACHED (`outside`).
- NOBODY IS SHOWN OR ASKED ANYTHING: `present`, `ask`, `background_ask`.
  Another app's plugin that needs the person's approval on the way answers
  `needs-user`; no page is put on top and no page is told a request waits.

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
dock, or one of the pages that keep an address of their own: the list at
the top) is not held to this: its calls are the person's, as ever.

The same holds on the legacy path for what the dock has the frame ask a
plugin when a role is used (`render`, `working-on`, `level` and `wrap` of
the roles hook): the plugin that is asked adds nothing to a transaction
and nothing is pushed for it; only what the bottom layer signs is sent.

## Rules that do not change

- A plugin that is only asked something (the dock's own questions, and the
  roles hook's) has nothing signed, no key of the person's used, no outside
  host reached and nobody shown anything: it may only read (section 14).
- A page reaches its own app's plugin and no other.
- No page of an app holds a token or sets a session.
- Nobody but the owning app asks about its actions: the dock shows whose
  page is speaking and switches; it never draws the question.
