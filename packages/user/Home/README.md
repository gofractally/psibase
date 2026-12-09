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
14. **Apps are shown by a coloured letter**, not their own icons. No app
    publishes an icon the dock could read without asking that app's host.

15. **The Terminal (`cli`) is one of the apps in the dock, and keeps its own
    supervisor frame.** It runs other apps' text screens inside its page and
    names the app each one speaks for, under the narrower rule the supervisor
    has for the network's terminal page (an app's own actions only). Carried
    through the dock's one supervisor as an ordinary app, every one of those
    screens would be taken for `cli` itself; carried with the dock's word for
    each named app, they would get the dock's wider rule. So for now its
    plugin calls are its own frame's, as the terminal page's, under `cli`'s
    own session. WHAT A PERSON MEETS: a screen in the Terminal that needs
    another app's approval (a payment the wallet has to allow) is told so in
    that app's words and is not shown the approval there; they open the
    Wallet from the dock, decide it under its waiting requests, and repeat
    the action in the Terminal. The dock's approval page is not put up for
    it. Alternative, not built: the dock carries the terminal's
    channels with a second mark ("the terminal page, in the dock") that keeps
    the narrower rule, and carries its three own requests (a view's file,
    which apps have views, a file chooser's answer).

## Not done

- The wallet's page still makes a supervisor frame of its own for the parts
  of it that use the older supervisor, and the Terminal's page makes one by
  design for now (decision 15). Every other frame of the supervisor's host on
  the tab is the dock's one. The walk asserts exactly that.
- Where the browser keeps a frame's storage apart for each top-level page, the
  dock is not entered by itself: the person presses Sign in. A press within a
  minute of the dock's own quiet try is answered with nothing (the sign-in
  page takes one unasked round per app a minute); the walk waits it out. A
  person who presses at once has to press again later. Not fixed here.
- Safari, iOS and Firefox have not been run. `ui/e2e/home.mjs` runs in
  Chromium, and in Chromium with frames' storage kept apart per top-level
  page (the suites' Safari switch).
- Bridge and Symbols appear in the list only where their packages are
  installed and their pages allow the dock to frame them.

## Run the tests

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
