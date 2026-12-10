# Home: the dock

`home.<network>` is one top-level page of the network's own. It shows who is
signed in and the apps this network has, and runs each app's own page in a
frame beside the list. gofractally/psibase#2444. What an app's page must do
to run here is in `../Supervisor/DOCK-APPS.md`.

## What it is

| Part | Where |
|---|---|
| The page: header, the list of apps, the stage, the approval panel, the bar | `ui/index.html`, `ui/src/main.ts`, `ui/src/dock.css` |
| Addresses (`/@<app>/<the app's own path>`) and what is kept per account | `ui/src/desk.ts` |
| The one supervisor for every app, and what is carried to it | `ui/src/carry.ts` |
| A window of another network: which addresses, and the small frame that opens it | `ui/src/outside.ts`, `ui/src/opener.ts`, `ui/opener.html` |
| What an app's page does differently in the dock | common-lib `src/dock.ts`, `src/client-plugin.ts`, `src/account.ts` |
| The supervisor's side | Supervisor `ui/src/host/shell.ts`, `host.ts` (`dock-present`, `dock-dismiss`, `undecided`), `consent.ts` ("THE DOCK"); the broker's `show_others_for` |

## The rules it keeps

- **One supervisor.** The dock holds the only frame of the supervisor's host.
  An app's page speaks to its own plugin through the dock, which names the app
  by the frame it made for it, never by anything a page said.
- **Nobody navigates.** When another app's plugin needs the person's decision,
  the dock puts THAT app's own approval page on top of the app that asked and
  takes it away when it is decided. The call that asked waits, and is then
  answered.
- **The dock never asks about an app's action.** It draws a bar over the
  approval page with the owning app's name and who asked, and nothing inside
  the page.
- **No app's origin holds a token or sets a session.** The dock's page holds
  neither; signing in, switching and signing out are the network's own pages,
  at the top.

## Decisions a reader of the page could not guess

Each with the alternative that was not taken.

1. **One account for every app in the dock: the dock's.** An app's page in the
   dock acts as whoever the dock is signed in as. Alternative: each app keeps
   its own account, as on its own host; then every switch of account is a
   round per app.
2. **Each app is still opened once per account on a device** ("Open Wallet as
   alice", one press, a round through the network's sign-in page and back).
   The node serves an app's files only to a visitor with a session at that
   app's host, so that every request is paid for by somebody. Alternative: the
   node serves a frame of the dock without a session; that changes who pays
   and was not done here.
3. **The dock lists every app the network has installed, always**, with a
   small dot beside the ones that are loaded, and no way to close one.
   Alternative: only the open apps, each with a close button (the experiment);
   it made the list change under the pointer and hid apps the person had not
   found yet.
4. **The dock is on the left; on a narrow screen it is a bar along the
   bottom.** The experiment's setting for moving it to the other three sides
   was removed.
5. **An app's frame is the size of the stage and scrolls inside itself**, as
   in a tab. Alternative: the frame as tall as its page with one scroll bar;
   it puts an app's dialogs off the screen.
6. **The approval page's address is made by the dock**: the owning app from
   the supervisor's word, the fixed path `/approve.html`, the request's id,
   the dock's account. Alternative: the route the plugin names; then a plugin
   chooses what is loaded over another app.
7. **One approval at a time.** A second request while one is up is answered
   at once with the owning app's own refusal, as if the person had closed it.
   Alternative: a queue.
8. **"Not now" on the dock's bar is not a decline.** It tells the supervisor
   nothing was decided: the asking app hears the owning app's refusal and may
   ask again; the request stays on record in the owning app until it runs out.
   Declining is the owning app's own button.
9. **An approval comes up over the app that asked, and that app is brought to
   the front.** If the person is in another app when a request arrives, the
   dock switches to the asker. Alternative: a badge on the asker's entry.
10. **A window of another network is a real window, not a frame**, because the
    other network's page has to run as the person signed in there. It is
    opened by a small frame of the dock's own so that the window's opener is
    not the dock's page. Measured: in Chromium the window then cannot send the
    dock's tab away; in Firefox it still can. That risk is accepted and
    written down in `DOCK-APPS.md` section 7.
11. **The dock asks before that window opens, every time**, naming the host.
    Alternative: remember a yes per app and host.
12. **An app's page in the dock may have signed what its own page may**: its
    own actions, a transaction several apps' plugins built, a standing
    permission, evidence. The network's terminal page stays narrower.
    Account-control apps (keys, the account's auth service) are not signed for
    from the dock: they keep their own pages.
13. **The header shows the network's host name**, not a name from the
    network's branding. The branding service was not read here.
14. **An app is shown by its own icon where its page carries one, and by a
    coloured letter otherwise.** An app's page in the dock tells the dock the
    icon it has in itself (`<link rel="icon" href="data:image/…">`, an SVG or a
    PNG of modest size); the dock shows it as an image and keeps it for the
    next visit. The dock asks no host for an icon file: an app without one
    would answer 404. So an app's icon appears after the app was first opened
    in this browser. Alternative: a fixed set of icons drawn by the dock for
    the apps it knows; then the dock, not the app, says what an app looks
    like.
15. **The Terminal (`cli`) is one of the apps in the dock, on the dock's one
    supervisor, under a narrower rule than the other apps.** It runs other
    apps' text screens inside its page and names the app each one speaks for.
    The dock passes that name on for the frame it made for `cli`, and for no
    other, marked as the terminal page's; the supervisor then holds each such
    channel to the rule it has for the terminal page at its own address (the
    named app's own actions only: no transaction several apps built, no
    standing permission, no evidence), under the dock's session. WHAT A
    PERSON MEETS: a screen in the Terminal that needs another app's approval
    (a payment the wallet has to allow) is told so in that app's words and is
    not shown the approval there; they open the Wallet from the dock, decide
    it under its waiting requests, and repeat the action in the Terminal.
    Alternative: give the terminal's screens the dock's wider rule and the
    approval page; then a text screen could have signed whatever an app's
    page can.

## For decision: removing the one-time "Open <app> as <you>" press

Not built. Today the first time an app is opened in the dock as an account on
a device, the dock says "<App> has not been opened as <you> on this device
yet" and one press takes the person through the network's sign-in page and
back. It is there because of one rule of the http service: an app's host
serves its files only to a visitor who has a session AT THAT HOST, so that
every request is paid for by somebody (gofractally/psibase#2328). The dock's
session is at `home`'s host, not at the app's.

**What would change.** The http service
(`packages/system/HttpServer/src/HttpServer.cpp`) would serve an app's files
to requests that come from a frame of the dock, on the strength of the DOCK's
session, and bill them to the dock's account:

- the frame's document (the request the dock's page already may make), and
- what that document then loads from its own host: its scripts, styles and
  images, and `/common/*`.

The app's page already acts as the dock's account once it runs (the one
supervisor), so nothing in the page or the dock would change except that the
"not opened yet" note and its round go away, in every browser.

**What it has to solve, and risks.**

- *Knowing a request is from a frame of the dock.* The document's request
  says so (it is a navigation to a frame, asked by `home`'s page). The
  requests that follow do not: they come from the app's own page, at the
  app's own host, with no session cookie there. So the node has to give the
  framed document something to carry: a session at the app's host that is
  marked "by the dock, for <account>". That is a session at an app's host
  made without the visitor's word for that app, which today is exactly what
  the sign-in page's "Continue as" asks for.
- *The meaning of entering an app.* "An app learns of an account only at the
  visitor's word" becomes "opening an app in the dock is that word". The
  dock should say so once.
- *What that session can do.* It must be good for the app's FILES and
  nothing else: not for the app's private queries at its own host as the
  account, and not outside a frame of the dock. If the same cookie also
  worked at the top of the app's own address, opening an app in the dock
  would sign the person in there too, silently.
- *Billing.* The dock's account pays for the files of every app it opens. An
  app could serve large files to raise that; the limits on an account's
  usage then have to hold.
- *It changes a system service* (`http`), on both node implementations, and
  the rule it loosens is the one that keeps one app's page from using what
  the visitor has at another app's host.

**Tests that would prove it.** In the http service's own tests: a frame's
document asked by `home`'s page with the dock's session and none at the app
is served and billed to the dock's account; the same request from any other
host's page, with no Referer, or as a POST is refused as now; the session it
hands the framed document is refused for a query and for a top-level page;
usage is charged to the dock's account and stops at its limit. In the dock's
walk: a new account opens the wallet from the dock with no note and no round,
with frames' storage shared and kept apart; at the wallet's own address the
same browser is still asked "Continue as".

## A browser that sends no Referer

The dock's page asks an app's host for one thing, the document of the app's
frame, and the http service lets that through only when it can tell that the
page asking is `home`'s. For a frame's document the browser sends no `Origin`,
so the node reads the `Referer` (the dock's page asks the browser to send its
origin, never its address). The browser's own label (`Sec-Fetch-Site:
same-site`, `Sec-Fetch-Dest: iframe`) says that some page of this network
asks for a frame; it does not say which.

**With the Referer stripped** (a browser setting such as Firefox's
`network.http.sendRefererHeader = 0`, some privacy extensions, some company
proxies) the node cannot tell the dock from any other app's page and answers
403. WHAT THE PERSON SAW before the dock's own message (read from the code):
the app's place on the stage shows a line of
text from the node (`{"error":"a page may not ask another app's host; …"}`);
after a moment the dock adds "<App> has not been opened as <you> on this
device yet", and pressing its button goes through the sign-in page and comes
back to the same thing. No app can be opened in the dock, and nothing says
why.

**Is that acceptable?** Not as it read before the dock's own message (1): the
refusal is right, but the words were wrong and the button led nowhere. The
second is a decision:

1. BUILT: the dock tells this case apart and says it in words, with no button:
   "Your browser is set not to tell sites where a request comes from, so
   <App> cannot open here", and a link, "Open <App> in its own tab", which
   still works. It knows by either of two signs (`desk.ts whyNotShown`): the
   browser did not say who asked for the dock's own small frame
   (`document.referrer` there is empty: a browser setting), or the person
   already went through the "open as" round for this app in this tab and
   its page still does not show (an extension or a proxy that takes the
   header off on the way: the first time the ordinary note and its one round
   are still shown).
2. Or the node lets any page of this network ask for a frame's document, and
   leaves who may frame a page to that page's own `frame-ancestors`, as for
   any site. The asking page cannot read the answer and a GET changes
   nothing; what is given up is that the node itself keeps other apps from
   framing an app that forgot its policy. That is the owner's to decide.

## What a person will notice is unfinished

For someone using the dock on the two-network demo, in the order they meet
it, each with what it needs.

| What they notice | Why | What it needs |
|---|---|---|
| The first time each app is opened, the dock says "<App> has not been opened as <you> on this device yet" and one press takes them through "Continue as" and back. Once per app, per account, per browser | The node serves an app's files only to a visitor with a session at that app's host | The owner's decision on the http service serving a frame of the dock on the dock's session ("For decision", above); then a change to that system service on both nodes |
| In Firefox, the Wallet's own page stays empty in the dock. (The wallet's approval page and everything that asks the wallet still work.) | The wallet's page still uses the older supervisor in a frame of its own, which has no session where the browser keeps a frame's storage apart | The wallet's builder moving its page to `clientPlugin()` only |
| In Firefox, the dock shows "Welcome" and Sign in although they are signed in to the network, and they press Sign in once | The dock cannot see the network's sign-in where frames' storage is kept apart | Nothing planned: one press |
| An app shows a coloured letter until it was opened once in this browser; some apps always do | The dock shows the icon an app's page carries in itself and asks no host for one. Wallet, Exchange, Symbols, Files, Contacts and Favor carry none | Each app's builder adding an icon to its page (`<link rel="icon" href="data:image/svg+xml,…">`) |
| A text screen in the Terminal that needs the wallet's approval is told so and not shown the approval there | The Terminal's screens are held to a narrower rule than an app's page (decision 15) | The owner's decision whether a text screen may have the wider rule |
| A window of another network opens as a separate browser window, after the dock's own question each time | That page must be signed in on its own network, which a frame cannot be; the dock asks so that nothing opens unasked | Nothing planned. Remembering a yes per app and host is possible |
| In Firefox, that window could send the dock's tab to another address | Measured: Firefox lets a window navigate the top of the page that opened it, also when a frame opened it | Accepted (DOCK-APPS.md section 7); nothing planned |
| The answer after a payment reads "paid" with no transaction id | The browser's key store hands back the block, not the id | The key store's side returning the id (Supervisor) |
| Safari: nothing here is verified | The demo's `.localhost` names rule Safari out; no run on Safari itself | A run by hand on a network under a name Safari accepts |
| An app in the list cannot be closed or unloaded | Left out on purpose (decision 3) | A decision; small |

## What the dock will and will not show (the tightening of 12-09)

`SESSION-MODEL.md` beside this file says why. What a person meets:

- **Only the apps of the dock's list are shown in it.** An address that
  names any other account (`home.<network>/@<account>/`) gets one line, "…is
  not one of the apps here.", and a link that opens that site in a tab of its
  own. Alternative not taken: showing any account's site in a frame, as
  before; such a site was told who is signed in.
- **An app whose own host is entered as another account is taken away**, not
  covered: the dock's note says which account it is entered as, with the one
  press that opens it as this one. Alternative: leaving its page under the
  note, which showed one account's figures in another's dock.
- **Another app's approval page is put on top only for the app in front**,
  and takes no press for 1.2 s after it appears. A background app's request
  is answered "not now"; it is not brought forward. Alternative: bringing
  the asking app forward, as before.
- **A background app's calls are still carried** (a wallet stays current
  while another app is in front); nothing is raised for it.
- **When the account changes, every app's frame is discarded.** After a
  switch in the dock the page is loaded anew. If the account changes in
  another tab, the dock notices from the supervisor, tells no app, drops
  every frame and starts again as the account signed in now.
- **An app that cannot open here** after its round is said so without
  blaming the browser, unless the browser really says nothing of who asks.

## Not done

- The wallet's page still makes a supervisor frame of its own for the parts
  of it that use the older supervisor. Every other frame of the supervisor's
  host on the tab is the dock's one. The walk asserts exactly that. Where the
  browser keeps a frame's storage apart, the wallet's own page does not come
  up in the dock until it is moved.
- Where the browser keeps a frame's storage apart for each top-level page
  (Safari, and Firefox), the dock is not entered by itself: the person presses
  Sign in, once. (A press is never taken for the dock's own quiet try:
  Supervisor `sign-in/quiet.ts`.)
- Safari, iOS and Firefox have not been run. `ui/e2e/home.mjs` runs in
  Chromium, and in Chromium with frames' storage kept apart per top-level
  page (the suites' Safari switch).
- Bridge and Symbols appear in the list only where their packages are
  installed and their pages allow the dock to frame them.

## Run the tests

The walk's asking app stands at the account `bridge` (the dock shows only
listed apps), so the chain under test is booted WITHOUT the Bridge package.

```sh
cd packages/user/Home/ui && yarn vitest run
cd packages/user/Supervisor/ui && yarn vitest run
cd packages/user/CommonApi/common/packages/common-lib && yarn test
# a browser against a chain booted by tools/tokens-demo/demo-chain.sh with the Home package installed;
# from a directory that holds lib.mjs, home.mjs and node_modules/playwright-core:
PSIBASE_HOST=<name>.lvh.me NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca-lvh/ca.pem PSIBASE=<build>/rust/release/psibase \
CHAIN_DIR=<the chain's directory> SHOP_PLUGIN=<echo_plugin.wasm> VERIFY_WASM=<build>/VerifyMirror.wasm \
VERIFY_SCHEMA=<build>/VerifyMirror-schema.json node home.mjs <port>
# the same with frames' storage kept apart per top-level page (Vault/e2e/partitioned.mjs beside it):
VAULT_PARTITIONED=1 FRAMES_PARTITIONED=1 VAULT_APPROVE=1 … node --import ./partitioned.mjs home.mjs <port>
```
