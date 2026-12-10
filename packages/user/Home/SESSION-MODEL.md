# The session model, and what the dock changed

For the owner, to be read in ten minutes. Every statement names the file and
line it was read from, at `bytemaster/head` = `210e831ed5`. "Read" means read
in the code; "run" means a browser walk showed it. Where neither, it says so.
Nothing here argues for anything.

Short names for long paths:

- `http` = `packages/system/HttpServer/src/HttpServer.cpp`
- `common` = `packages/user/CommonApi/src/CommonApi.cpp`
- `host/` = `packages/user/Supervisor/ui/src/host/`
- `sign-in/` = `packages/user/Supervisor/ui/src/sign-in/`
- `lib/` = `packages/user/CommonApi/common/packages/common-lib/src/`
- `dock/` = `packages/user/Home/ui/src/`

**The three findings to read first** (details in Part B, entry 3):

1. Under the dock, an app's page acts as the DOCK's account, not as the
   account the app was entered as. The check asks whether `home` is entered,
   not whether the app is (`host/consent.ts:452-460`).
2. The dock frames ANY account's site named in its address
   (`home.<network>/@<account>/`), not only the apps in its list
   (`dock/main.ts:788`, `:219`), and tells that page the account's
   name (`dock/main.ts:455`).
3. Together: for an app whose page loads without a session at its own host
   (an app that made itself public), or one entered there as a DIFFERENT
   account, the per-app "Continue as" no longer decides whether that app
   learns the dock's account or can have its own actions signed as it. Read,
   not run.

---

## Part A. The rule before the dock

Before = `d8265c91b6`, the commit before the dock first existed
(`48f1cb44ce`, 12-08 00:28). The lines below are today's; where today's
differs from before, Part B says how.

**A1. What a session is and where it lives.**
A session is a token the transaction service issued, kept as a cookie of ONE
host: `__Host-SESSION`, `Path=/; SameSite=Strict; Secure; HttpOnly`
(`common:90-107`). `__Host-` binds it to that exact host; a page's script
cannot read it. Each app's host (`tokens.<network>`, `ipfs.<network>`, …) has
its own. The node reads who a request is from by handing the request to the
transaction service (`http:412-423`). Beside it are two cookies for the whole
network that no app is shown and that do not say who the user is to an app:
`__Secure-VISITOR` (who is billed, `common:563-572`) and `__Secure-ANON` (a
browser nobody is signed in on, `http:676-687`).

The supervisor's origin keeps its own records in its own storage: which
accounts this browser holds, and for each app which account was chosen for it
(`sign-in/device.ts:295-304`). The user's keys are in the vault's origin.

**A2. How an app's host gets a session.**
A page load of an app's host with no session is answered with a redirect to
the app's entering page or the supervisor's sign-in page (`http:815-880`).
There, if no account was chosen for this app in this browser, the person is
asked and presses "Continue as <name>" (`sign-in/main.ts:904-921`,
`sign-in/account.ts:179`); the comment at `sign-in/main.ts:904-909` gives the
reason: "an app never learns of an account the visitor uses elsewhere". Once
chosen, the choice is remembered for that app (`sign-in/main.ts:855`) and
later visits enter with no question (`sign-in/main.ts:910`, `:926`). The
wallet alone is entered as whoever the browser is signed in as while no
choice was made for it (`sign-in/device.ts:295-299`).

The cookie itself is set in two ways, both only from the supervisor's origin:
a form the sign-in page posts to the app's host (`/common/accept-session`,
`common:971-990`: "Any other page posting here could plant its own session …
An app's origin is not trusted to say who its visitor is"), and
`/common/set-host-cookie` (`common:1097-1154`), which the supervisor's login
plugin calls (`packages/user/Host/plugin/auth/src/lib.rs:54`).

**A3. What the node serves to whom.**
- No app code runs for a request nobody can be billed for; an app's page is
  for an account (`http:804-819`). An app that made itself public answers
  whoever comes (`http:811-812`, `:444-449`).
- A page of one app may not ask another app's host. The check
  (`http:696-755`): a request the browser labels `Sec-Fetch-Site: same-site`
  whose Origin or Referer names another subdomain is refused with
  `{"error":"a page may not ask another app's host; use /proxy/<service>/ on
  its own host"}` unless it is a top-level page load, or comes from the
  supervisor or a node service (`trustedSource`, `http:548-551`), or is the
  vault's two frame documents (`http:716-719`).
- Even where let through, a cookie on a cross-origin request is not taken as
  the user speaking: the user is dropped and the request only billed
  (`http:637-643`).
- `/proxy/<other>/…` on the app's own host reaches another service "from
  NOBODY" (`http:915-929`).
- `/common/whoami` tells a host's own page which account its session is
  (`http:895-912`).

**A4. What an app's page can do with its session.**
Its HTTP requests to its own host are the user's. For chain actions it talks
to the supervisor's frame, which signs a transaction for a page of app `p` as
user `u` only if the key store has `p` entered as `u` and exactly one of
(`host/consent.ts:12-46`):
- OWN: every action's service is `p`.
- STANDING: every action's service is another app `s`, `s` is entered as `u`
  too, and the host holds a record that `s`'s plugin said the user gave `p` a
  standing permission.
- JOINED: actions of `p` and of listed other apps, each of which is entered
  as `u` and whose own plugin added its action and said the user allowed it.
  (Landed 12-08 19:57, `67da95ac96`: Part B entry 10.)
- CONFIRMED: refused.
Never an action of an account-control service except from its own page
(`accounts`, `setcode`, `staged-tx`, `packages`, `transact`, `auth-*`:
`host/consent.ts:335-336`).

**A5. Who could frame what.**
- An app's site: itself only. The default policy of a site is
  `frame-ancestors 'self'` (`packages/user/Sites/src/Sites.cpp:120`; the same
  for a site kept in Files, `packages/user/Ipfs/query-service/src/site.rs:78`).
- The supervisor's frame for apps (`/host.html`): any page of this network
  (`frame-ancestors {{root}} *.{{root}}`,
  `packages/user/Supervisor/postinstall.json:34-35`). The same before.
- The sign-in and switching pages: nobody (`sign-in/switch.ts:98-100`).

**A6. What the supervisor's frame trusted about the page that spoke to it.**
One thing: the ORIGIN the browser reports for the window that posted. The app
is read from it, never from the message (`host/frame.ts:410`). One exception
existed: a page of `cli` (the network's terminal page) may name the app a
channel is the view of, and then only that app's OWN actions are signed, with
`cli`'s own session (`host/shell.ts:1-47`, before: `viewOf` admitted `cli`
alone).

---

## Part B. What landed that touches any of that

One entry each: before / now / who gains what / a hostile APP's page / a
hostile OTHER SITE / what still stops it / how to revert. Reverting one
commit may not apply cleanly, because later ones build on it; the commit named
is where the change is.

### 1. The node lets a page of `home` ask an app's host for a frame's document

- **Before:** such a request was refused with the rest (A3).
- **Now:** a GET navigation whose destination is a frame and whose Origin or
  Referer names `home` is let through (`http:720-741`; `dockApp = "home"`,
  `http:460`).
- **Who gains:** the page at `home.<network>` can make an app's host answer a
  frame's document. Because `home` and the app are the same site, the
  browser sends the app's `SameSite=Strict` session cookie with it, so the
  app's page loads AS whoever that host is entered as.
- **Hostile app's page:** before and now refused: the source must be `home`.
  A page cannot set Origin or Referer to another origin (`http:477-480`).
- **Hostile other site:** not affected: its requests are not `same-site`, so
  this check never sees them (`http:526-527`); the Strict cookie is not sent.
- **What still stops it:** whether the browser draws the document is the
  app's own policy (entry 2). The dock's page cannot read the frame. A
  browser that sends no Referer is refused (the dock then says the app cannot
  open here).
- **What it relies on:** the Referer header being truthful, and the account
  name `home` being the network's own (who may create or replace the account
  `home` on a network is not checked here: Part D).
- **Revert:** `48f1cb44ce` (the `http` part).

### 2. Apps' `frame-ancestors` name `home`

- **Before:** `'self'` for every app (A5).
- **Now:** `'self' home.{{root}}` for Wallet, Exchange
  (`packages/user/Tokens/site-settings/_csp`,
  `packages/user/Exchange/site-settings/_csp`), Bridge, Contacts, Favor,
  Files, Profile, Symbols (each package's `service/Cargo.toml`, the `setcsp`
  line) and Terminal (`packages/user/Cli/postinstall.json:8`). Resources
  (`packages/system/VirtualServer/site-settings/_csp`) still says `'self'`,
  which is why it does not open in the dock (run: the browser reports the
  policy violation). Changing it is this same decision and was not made.
- **Who gains:** the page at `home.<network>` may show these apps' pages in
  frames, over which it draws its own header, notes and, on top, another
  app's approval page.
- **Hostile app's page / other site:** neither is named, so neither can
  frame these apps; clickjacking by them is refused as before.
- **What still stops it:** the list is one origin. `home` itself may be
  framed by nobody (`packages/user/Home/postinstall.json:8`,
  `frame-ancestors 'none'`).
- **Revert:** the `frame-ancestors` words in those files (`48f1cb44ce`,
  `5daa11af19`, `c2f30e6375`, and the Cli line).

### 3. The dock's ONE supervisor frame

- **Before:** each app's page held its own frame of the supervisor; the
  frame read the app from the page's origin and required THAT app to be
  entered as the user (A4, A6).
- **Now:** the dock's page holds one frame of `/host.html` for every app it
  shows. An app's framed page posts its requests to its parent, the dock; the
  dock forwards them on a channel it opens "as the view of" that app
  (`dock/carry.ts:126-134`).
  - *What tells the supervisor which app is calling:* the word `view` in the
    dock's message. The supervisor's frame takes that word only when the
    ORIGIN that posted is `home`'s or `cli`'s; from any other origin a
    message that names a view is refused whole (`host/shell.ts:77`, `:89-95`,
    `host/frame.ts:431-436`).
  - *How the dock knows which app a framed page is:* by the frame window it
    made for that app and the origin the browser reports
    (`dock/main.ts:428-430`). The app's page cannot name another app: the
    dock ignores a `view` from any page but the terminal's
    (`dock/carry.ts:131`).
  - *Whose session:* the dock's. The channel's session app is the origin's
    app, `home` (`host/frame.ts:441`), and in the check every "is entered as
    the user" is asked of `home`, not of the app
    (`host/consent.ts:452-460`).
  - *What is signed:* "what an app's own page may have signed, its page in
    the dock may" (`host/consent.ts:446-449`): OWN, STANDING, JOINED and
    evidence, never an account-control service (`:457`).
- **Can app A's page in the dock cause an action of app B's service to be
  signed?** Only as on its own page: if B's own plugin added the action and
  said the user allowed it (JOINED), or B's plugin recorded a standing
  permission for A (STANDING). What differs under the dock: the requirement
  "B is entered as the user in this browser" is met by the dock's session,
  whether or not the person ever entered B
  (`host/consent.ts:460`, `:504`, `:526`).
- **Who gains what:**
  - The page at `home.<network>`: it can open a channel as ANY app and have
    that app's own actions signed as the dock's account, unasked. Before, no
    single page could. The dock's own script is the whole of that trust
    (its policy: `script-src 'self'`, no inline script,
    `packages/user/Home/postinstall.json:8`).
  - Any account's site: the dock frames whatever account its address names,
    with no check that it is one of the listed apps
    (`dock/main.ts:788`, `show` at `:219` tests only that the name
    is an account's form; the walk uses this for its test app `echo`). The
    framed page is told the dock's account (`dock/main.ts:455`; also
    `dock/carry.ts:118-122`), and its calls are carried whether or not the
    dock is showing its "not opened as you" note (`dock/main.ts:433` has no
    such condition).
- **Hostile app's page.** Before: it learned an account and could have its
  own service's actions signed only after the person pressed "Continue as"
  for it, and only as the account chosen for it. Now, if its page loads in
  the dock's frame, it is told the dock's account and can have its OWN
  service's actions signed as that account. Its page loads there when (a)
  the person entered it before, as any account; or (b) it made itself public
  (`http:811-818`). Its policy must name `home`, which is the app author's
  own to write. Getting the person there needs only a link to
  `https://home.<network>/@<app>/`. (Read, not run: Part D.)
  What it cannot do, before or now: name another app; have another app's
  action signed without that app's plugin's word; touch an account-control
  service; read another frame.
- **Hostile other site:** it cannot frame `home` (entry 2) and its messages
  are not from `home`'s origin. It can link to
  `home.<network>/@<app>/<path>`, which opens that app in the dock at that
  path (as a link to the app's own address opens the app).
- **Can a framed page, or a page that frames or opens `home`, forge the
  app?** Read: no. A framed page that posts straight to the supervisor's
  frame is seen with its own origin and is refused if it names a view
  (`host/frame.ts:431-436`). A page that opened `home` in a window can post
  to it, but the dock acts only on messages from windows it made
  (`dock/main.ts:428-430`).
- **What still stops it:** the origin checks above; the DENYLIST; the
  vouch record for STANDING; the plugin's word for JOINED.
- **Revert:** `30c3ea439c` (with `7c15468a03`, `35db611fb4`).

### 4. Another app's approval page shown on top, inside the dock

- **Before:** when app A's request needed app B's user decision, B's plugin
  refused with `needs-user`, and A's page sent the person to B's own page.
- **Now, in the dock:** B's plugin's `present` is passed to the dock on A's
  channel (`host/host.ts:1013-1029`), and the dock puts a frame of
  `https://<B>.<network>/approve.html?request=<id>&user=<account>` on top of
  A's page (`dock/main.ts:589`). A's call waits until B's plugin dismisses,
  or the dock says "Not now" (`host/host.ts:477-484`).
- **Who decides what is shown:** which app: the broker's stamp of the plugin
  that called `present` (`host/host.ts:1014-1016`), never a word of A's. The
  path is fixed. The request id is B's plugin's own, held to a form
  (`host/host.ts:1026`). The content is drawn by B's page from B's plugin.
- **Can an app trigger another app's approval page at will?** Yes: by
  calling a method of B's plugin that asks the user (a payment request). It
  could before as well, by sending the person to B's page; now B's page
  appears over A's with no navigation.
- **Can it cover or imitate it?** It cannot draw outside its own frame, and
  the approval frame is the dock's element above it. It can draw a look-alike
  INSIDE its own frame, which has no power to approve. It can time the
  request so the real page appears under a press the person was about to
  make; the dock adds no delay of its own (Part D).
- **Hostile other site:** no part.
- **Revert:** `30c3ea439c`.

### 5. `dock.window`: a window of another network

- **Before:** no such thing in the dock; a framed page can open no window
  (its sandbox, `dock/main.ts:170`).
- **Now:** the app in front may ask the dock for a window at an `https`
  address that is not a host of this network
  (`dock/outside.ts:17-28`). The dock asks the person in its own bar, naming
  the host; on the press a small frame of the dock's own opens it
  (`dock/opener.ts:47`), so the new window's opener is that frame, not the
  dock's page. When the window first speaks, the dock tells it which app
  asked (`{dock:1,type:"from",app}`, `dock/main.ts:748`); messages pass only
  between that window and that app.
- **Who gains:** an app in the dock can, with a press in the dock's bar,
  open a page of any https site and exchange messages with it. The other
  site learns the app's name, not the account.
- **Hostile app's page:** it can ask for a window to a site of its choosing;
  the person sees the host and presses or not. Outside the dock it could open
  a window itself on a press.
- **Hostile other site (the opened window):** measured: in Chromium it
  cannot navigate the dock's tab; in Firefox it can, through
  `opener.top` (`dock/opener.ts:5-12`). Accepted by the owner's decision of
  12-08; written in `packages/user/Supervisor/DOCK-APPS.md` section 7.
- **Revert:** `63d11e09a6` (and the window parts of `c4cec38283`).

### 6. `host::dismiss_to`, the hop and `proceed` (an app's OWN host, not the dock)

- **Before:** A's page read the refusal's text, built B's approval address
  itself and navigated.
- **Now:** the reply carries `needsUser: {app, hop}`; on the page's
  `proceed` the host answers with `{kind:"go"}` naming B (the broker's
  stamp), a fixed path, the request id and the user
  (`host/host.ts:486-509`); the frame turns that into an address of this
  network (`host/frame.ts:419-422`); the page library follows it only to an
  app host of this network (`lib/client-plugin.ts:477-495`). After the
  decision, B's plugin names where to go back to: an app's name and a path,
  from its own record, taken only on a request B's own page started
  (`host/host.ts:1074-1088`).
- **Who names the address:** forward: the host. Back: B's plugin (the asker
  as B recorded it, and the path the asker gave B).
- **Who gains:** nothing new for a page: a top-level page can always set its
  own location. The host cannot know a press happened; "the person pressed"
  is the page's word (`host/host.ts:498-503`).
- **Hostile app's page:** as before it can send its own tab anywhere. It
  cannot make B's page go to an address B's plugin did not record.
- **Hostile other site:** no part.
- **Revert:** `c4cec38283`, `98e535c049`.

### 7. `asked=1` on the sign-in page

- **Before:** a round a page started by itself for a signed-in browser
  (`quiet=1`) was sent back instead of asking a question, and a return within
  a minute counted as the same quiet round; a person's press inside that
  minute was swallowed.
- **Now:** an address with `asked=1` is never quiet and ends the note
  (`sign-in/quiet.ts:24-41`). The page library adds `asked=1` to every
  sign-in address it builds (`lib/account.ts:269-270`).
- **Who gains:** nothing: "any page can send a browser here without `quiet`,
  and then the questions are asked" (`sign-in/quiet.ts:14-16`). The
  questions themselves are unchanged.
- **Known wrong use:** one path nobody pressed for carries `asked=1` too
  (the shared account menu's re-entry, entry 9). Not changed; reported.
- **Revert:** `b580b658a6`, `71114cbe8d`.

### 8. The Terminal under the dock's supervisor

- **Before:** the terminal page had its own supervisor frame and `cli`'s own
  session; only the named app's OWN actions were signed (A6).
- **Now, in the dock:** its channels go through the dock's one frame, marked
  `terminal: true`. The frame takes that mark only on a channel it made
  because the origin was `home`'s (`host/frame.ts:437-440`). Such a channel
  gets the dock's session and the terminal's narrower rule: no STANDING, no
  JOINED, no evidence (`host/consent.ts:450-457`). Since `345d3ca26c` the
  page starts nothing until its own host says the dock's account.
- **Who gains:** the dock's page can mark any channel as the terminal's,
  which only NARROWS what is signed.
- **Hostile app / other site:** the mark from any other origin is refused
  (`host/consent.ts:451`).
- **Revert:** `c1fc8ea3a2`.

### 9. The shared account menu does not navigate in a frame

- **Before:** where an app's host disagreed with the supervisor about who is
  signed in, the page sent itself to the sign-in page, unasked.
- **Now:** in a frame it does nothing
  (`packages/shared-ui/hooks/use-switch-account.ts:273`, `lib/dock.ts:110`).
  At the top it still does, at most once in ten minutes.
- **Who gains:** nobody; one navigation fewer.
- **Revert:** `f8c8abfab2`.

### 10. Other changes in the broker, the host, sign-in or the http service

- **JOINED** (`67da95ac96`, 12-08 19:57; A4): a transaction several apps'
  plugins built is signed unasked when each other app's own plugin added its
  action and said the user allowed it
  (`rust/psibase_broker/src/broker.rs`, `tx_add_allowed`;
  `host/consent.ts:26-41`). What is NOT checked, in the code's own words:
  "that s's plugin really consulted the user's approval before it said so"
  (`host/consent.ts:36-41`). Before, such a transaction was refused.
- **The refusal and the `present` in one outcome** (`98e535c049`): an
  ordering fix inside entry 6; no rule changed.
- **The dock answers `session`, `accounts` and carries `network-name`**
  (`dock/carry.ts:118-122`, `lib/client-plugin.ts:644`): a framed page is
  told the dock's account and the network's name.
- **Not described here, landed 12-08 before tonight and not part of the
  dock:** outside hosts (`eecf5dec02`), `tx_prove` (`54060d4a5d`), verify
  services (`2a22852d06`), push levels in the transaction service
  (`38e252eb05`). They touch `host/` and the transaction service; I did not
  re-read them for this note.
- The http service changed in one place only since before the dock: entry 1
  (`git diff d8265c91b6 210e831ed5 -- packages/system/HttpServer`: 26 lines).

---

## Part B, corrected: what a review of this note found (12-09), and what the tightening changes

A reviewer read Part B against the code and found the three findings at the
top right and worse than ranked. Each line below was checked in the code.
Lines are of `210e831ed5`.

**More that was true on head:**

- **A link reaches another app's approval page with no "Continue as"**
  (entries 3 and 4 together). Any account can build a site, name `home` in
  its own frame policy and make itself public. `home.<network>/@<account>/`
  was framed and told the dock's account; `session` and `accounts` were
  answered to any framed page without even a hello (`dock/carry.ts:118-122`).
  That page could then call the wallet's plugin, and the wallet's approval
  page was put on top at a moment the page chose.
- **It came back every time.** `show` wrote the app into the dock's saved
  state before anything was checked (`dock/main.ts:217`), so such a site was
  loaded again whenever the dock opened.
- **A background frame went on working.** The carrier did not test that an
  app was in front (`dock/main.ts:433`): a frame the person was not looking
  at could call, sign, and bring itself forward with an approval page
  (`dock/main.ts:616`, "the app that asked comes to the front").
- **The approval page on top is loaded with ITS host's own session** and is
  told the dock's account in its address (`dock/main.ts:589`). If the
  wallet's host is entered as another account, it can show one account's
  figures while approving for another. The wallet's page compares the
  account with the plugin's state (`packages/user/Tokens/ui/src/approve/main.ts:297`),
  which in the dock is the dock's account, not with its own host's `whoami`.
- **Entry 7:** the library adds `asked=1` to every sign-in address, pressed
  or not (`lib/account.ts:269-270`). It tells nothing apart; only a caller
  that leaves it off is "not pressed".
- **Entry 8:** the Terminal in the dock names any app and has that app's own
  actions signed under the dock's session: it rests on `home`'s entry, no
  longer on `cli`'s (`host/consent.ts:452-460`).
- **Entries 1 and 2** rest on the NAME `home` (Part D, 15).

**What the tightening landing changes** (branch `claude/dock-apps-framed`;
each only narrows):

| Change | Where | What it stops |
|---|---|---|
| The dock frames ONLY the apps of its list. Any other account in the address gets a line and a link to a tab of its own: no frame, nothing told | `dock/main.ts` `show`, `isListed` | the link attack above |
| What was kept from before is held to the list; an unlisted account is never kept | `dock/main.ts` `start` | it coming back |
| Nothing is answered or carried for a page that is not a listed app's, or whose own host says it is entered as somebody else | `dock/carry.ts` `serves` | `session` and `accounts` to any frame |
| An app whose own host is entered as another account has its page TAKEN AWAY, not covered | `dock/main.ts`, `session` | one account's figures behind a note that names another |
| The approval page is raised only for the app IN FRONT, never brings an app forward, and takes no press for 1.2 s after it appears | `dock/main.ts` `ask`, `ASK_HOLD_MS` | a background app raising it; a press landing on it |
| If the supervisor's frame says somebody else is signed in than the dock shows, the app's page is not told; every frame is discarded and the dock starts again | `dock/carry.ts` `changed`, `dock/main.ts` `accountChanged` | a frame acting as the new account inside the old one's dock |
| The shared account menu's unpressed re-entry does not carry `asked=1` | `packages/shared-ui/hooks/use-switch-account.ts` | an unpressed round passing for a pressed one |
| Resources may be framed by `home`, as the other nine | `packages/system/VirtualServer/site-settings/_csp` | (a widening, approved by the owner 12-09) |

**Background frames, as decided:** nothing is raised for a frame that is not
in front; its calls are still carried, so a wallet keeps its balance current
in the background. Under the owner's rule (Part C) nothing is signed for an
app the person has not trusted, and one they trust may sign in the
background.

**NOT in that landing, and still true on head after it:** the three
findings at the top, for the apps OF THE LIST. A listed app whose page loads
without the person's round for it (it is public), or that is entered at its
own host as another account and lies about it, still acts as the dock's
account. Closing that is the entry check, which is built and held
(`claude/dock-entry-wip`): it cannot land before the dock can enter an app
itself, because in kept-apart browsers the supervisor's frame cannot read an
entry made at the sign-in page (Part D, 11). The Terminal (entry 8) and the
approval page's own `whoami` (the wallet's page) wait with it.

---

## Part C. The proposed rule (NOT built): look freely, ask before the first transaction

The owner's rule of 12-09, written out against the code. Nothing of it is
built. Where the code cannot do it as stated, it says **CANNOT AS STATED**.

**The rule in four sentences.**
1. An app the person presses in the dock's list opens at once, as their
   account, and may read: no "Open <app> as <you>" round.
2. Nothing an app's page asks for in the dock is signed until the person has
   said so for that app, to the DOCK, in the dock's own words.
3. "Don't ask me again" keeps that yes for that account and that app; without
   it the yes is for one transaction.
4. Only apps in the dock's list; any other account's site opens in a tab of
   its own with the ordinary sign-in.

**The question, as the dock would show it** (the dock's bar, over the app in
front; the app draws none of it):

    Symbols wants to publish transactions as alice. Each one uses your fuel.
    [ ] Don't ask me again: I trust this app
    [ Allow this one ]   [ Not now ]

### (A) Reads

- **What gives the app's frame its files and its queries.** The node serves
  an app's files only to a session at THAT app's host (`http:815-819`), and a
  service answers an account's own queries only to that account. Both come
  from one thing today: the supervisor's origin logging the account in to the
  app (`sign-in/main.ts:851`), which makes the app's query token and sets the
  app's host cookie through `/common/set-host-cookie` (`common:1097-1154`,
  supervisor's origin only). The dock's supervisor frame is of that origin.
  So (A) is: the frame does that login when the dock's page says "the person
  pressed <app> in my list". No change to the node. The frame has no such
  call today; the sign-in pages have it. Read, not run.
- **Only on the person's press in the list.** The supervisor's frame cannot
  see a press. It would believe the page at `home`, as it already believes
  that page about which app a channel is for. The dock's page can tell its
  own list's press from an app's `open-app`, from an address and from saved
  state, and would say "pressed" only for the first.
- **What the app learns.** The account's name; whatever its own service
  answers that account; whatever other apps' plugins choose to answer it (as
  today: the wallet's "let this app see my balances" stays the wallet's).
- **What a query costs and to whom.** The request is the account's
  (`http:634-643`, `:804-819`). Whether a query takes fuel or anything else
  from the account, and what bounds a page that only queries, I did not
  establish (Part D).
- **Whether the app's own address then shows the person signed in.** Yes. It
  is the same session a "Continue as" makes: same cookie, same record. See
  (C): this is where the rule leaks.
- **Kept-apart browsers (Safari, Firefox).** The login would happen inside
  the dock's own storage, so the dock's supervisor would know of it there,
  which it cannot know of a round made at the sign-in page (Part D, 11). The
  cookie is set by a request from a frame two levels down to a host of the
  same site; it should be kept; not run.

### (A2) DECIDED (the owner, 12-10): entered for reading, by a press or by another app's request

- **A click on an app in the dock's list enters that app silently:** it reads
  at once, as (A) says.
- **An approval page raised because ANOTHER app asked is entered silently
  ONLY FOR READING** what it needs to draw its question. The question itself
  is the consent: no extra press is added before it. (Today, and in the dock
  as it is being moved to the supervisor's host, an owning app that was never
  opened gets the dock's "has not been opened as you" note with one press
  before its page is put on top: gofractally/psibase#2473. That press goes
  when this is built.)
- **So "entered for reading" is a real state, narrower than "may sign".** An
  app entered that way by another app's request can read, as the account,
  what its approval page needs, and can have NOTHING signed until the person
  answers its question; and, for its own pages opened later, until the
  dock's first-write question is answered. It is the same line the four
  levels draw between Read and Write ((F)).

**Build order (after the dock's move; not started).**

1. *What the core holds for an account and an app:* one record in the
   supervisor's own store: the LEVEL (blocked, read, write, write in the
   background), and how it was reached (the person's press in the list; an
   approval page raised at another app's request; the first-write question;
   Settings). Absent: never entered. Written only by the core, in the dock's
   page; read by the core wherever it runs.
2. *Entering for reading.* When the dock opens an app from the list on a
   press, or raises an owning app's approval page, and that app has no
   record: the core makes the app's login for the account (what the sign-in
   page does after "Continue as"), writes the record at level READ, and only
   then makes the frame. No page is shown in between. An app at level
   BLOCKED gets nothing.
3. *Reading-only at the signing check.* One more condition in the check
   before the key (`host/consent.ts`), in every branch: the app whose page
   asks must be at level WRITE (or above) for the account, or hold a yes for
   this one transaction from the dock's first-write question. For an
   approval page the owning app's OWN action, added to the asking app's
   transaction, is covered by the person's answer on that page, as today
   (JOINED): the answer is the consent for that action and for no other.
   READ signs nothing else.
4. *Reading-only at the app's own host.* **The hard part, OPEN.** The login
   of step 2 gives the app's host an ordinary session, and at the app's own
   address the app's page then asks the HEADLESS supervisor to sign, with no
   dock. So the level must be checked by the headless core too (step 3 says
   "wherever it runs"), and the record must be readable there. In browsers
   that keep a framed origin's storage apart, the headless frame under an
   app's own page does not see a record the dock wrote: there it must fail
   closed (no record, nothing signed) and the person raises the level either
   in the dock or by the sign-in page's "Continue as" at the app's address,
   which writes WRITE into that page's own storage. What the app's host
   session itself can do (its service sees the account on the page's
   requests) is not narrowed by any of this: "read" means the app reads as
   the account, which is what the owner's rule grants.
5. *The dock's first-write question* (B), which moves an app from READ to
   WRITE, or signs one transaction and leaves it at READ.
6. *Settings* ((F)) to see and change the level; the signing record ((E)).

Each of 2 to 5 needs its failing test first: an app entered for reading by
another app's request has an action of its own refused at the check; the
same after its approval is answered is signed for that one action only; an
app at READ opened at its own address signs nothing.

### (B) Signing

- **Where the question goes.** Every transaction passes one check before the
  key (`host/consent.ts:12-46`; called at `host/frame.ts:190`). For a channel
  the dock opened, the check would need one more thing: a record "account u
  allowed app p to publish" in the supervisor's own store, or a yes for this
  one transaction. Absent both, the supervisor's frame asks the dock's page
  to ask, and waits. The dock shows the question; the answer goes back to the
  frame; "don't ask again" is written by the frame in its own store (as the
  standing-permission records are, `host/vouches.ts`).
- **What it covers.** The app's OWN service's actions (OWN), and the app's
  part of a transaction several apps built (JOINED). Another app's action in
  it is still that app's own question on its own page, as now.
- **A first payment from a new app is two questions. CANNOT AS STATED in the
  order "the dock's, then the wallet's".** The check runs when the finished
  transaction is to be signed. The wallet's approval page comes up earlier,
  while the transaction is being built (`host/host.ts:1013-1029`). So the
  order would be: the wallet's page, then the dock's question. A "Not now" at
  the dock then wastes the wallet's yes. Asking first needs the question
  moved to where an app's plugin BEGINS a transaction; whether the broker can
  hold a plugin there I did not establish.
- **The same guards as the approval page:** only for the app in front, never
  for a background frame, and no press taken for a moment after it appears.
- **Taking it back.** The dock would list "apps you trust to publish" from
  the frame's store, each with a remove.
- **The Terminal in the dock (D):** the same record, per app whose screen
  asks; the question names that app, not the Terminal.

### (C) What replaces "Continue as", and what does not change

- **In the dock:** nothing for reads; the dock's question for writes.
- **On an app's own host: CANNOT AS STATED that "nothing changes" and the
  rule still holds.** After (A) the app's own host has an ordinary session.
  At its own address the app's page then signs its own actions unasked, as
  today after "Continue as" (`host/consent.ts:17-18`), with no dock to ask.
  An app the person only looked at in the dock could have them open its own
  address (a link, a new tab) and publish there. Three ways to close it,
  each the owner's to choose:
  1. The "allowed to publish" record is required everywhere, not only in the
     dock. Then an app's own address needs a place to ask; today the
     supervisor shows nothing in an app's page. The sign-in page's "Continue
     as" could write the record (a round there IS the person's word).
  2. An entry the dock made is marked in the supervisor's store as "for
     reading", and the check refuses to sign for an app so marked on any
     page until a "Continue as" round or the dock's yes. In kept-apart
     browsers the store is per top-level page, so the mark made in the dock
     is not seen at the app's own address; what happens there is Part D, 11.
  3. Accept it: the dock is the careful door, the app's own address is as it
     always was.

### (E) A record of what was signed, and where the person reads it

The owner's addition of 12-09. Not built.

- **The record.** Kept by the supervisor's frame under the dock, in the
  supervisor's own store on the device, one entry for every transaction it
  signs there: the time, the account, the app whose page proposed it, each
  action by service and method, which app's plugin added each (the page's
  app for its own; for a joined action, that action's own app:
  `host/consent.ts:26-41`), whether it went out on a one-time yes or on kept
  trust, and what came back (the block it was applied in, or the refusal's
  words). Written before the transaction is handed to the key and completed
  when the answer comes, so that a crash leaves "signed, outcome not known",
  never nothing. Bounded: the last 500 entries or 90 days for an account,
  whichever is less (a proposal). Never leaves the device; removed with the
  account's other data there. Not on chain.
- **The transaction's id (corrected 12-09): the node says it, the
  supervisor drops it.** The node's reply to a push names the id; the
  supervisor reads only the block from it
  (`packages/user/Supervisor/ui/src/supervisor.ts:90-100`, `:1116`) and the
  host hands on an empty id (`host/frame.ts:200-201`). Keeping it is a
  change in the browser host alone, and the first step of `TX-STATUS.md`.
- **The cost (corrected 12-09).** A per-transaction figure exists: at the
  settlement of every transaction the resource service sends its payer one
  record, `Billed`, with size, time and storage, each one's cost, the total
  and the fuel left
  (`packages/system/VirtualServer/service/src/events.rs:60-72`,
  `rust/psibase/src/services/virtual_server.rs:1010-1035`). It is sent as a
  UI event to the payer, stored nowhere, unless the account turned it off;
  an account that asked for a kept history also gets it as a history event.
  (An earlier version of this note said the chain's record is "by block,
  opt-in and of disk": that is the disk history the Resources page lists,
  not this record.) What is missing is the way from that record to the
  dock's entry for the same transaction: the supervisor is not handed it
  with the push's answer. `packages/system/Transact/TX-STATUS.md` (branch
  `claude/tx-status`) is the design for that. Until it is built: "cost not
  recorded".
- **Who may read it.** One app: Resources (`vserver`), and only in the dock.
  The rule: the supervisor answers the question only to a host call the
  broker stamps as made by `vserver`'s own plugin, on a channel the dock
  opened for `vserver`'s page. Why that app: it is the network's own
  (`packages/system/VirtualServer`, installed in every default set,
  `CMakeLists.txt:1894`, `:1904`), as the Terminal is. Why no other: the list
  says which apps a person uses and what each did. It is again a trust in a
  NAME (Part D, 15 applies to `vserver` as to `home`). The alternative that
  trusts no app: the dock's own page shows the list, and Resources links to
  it.
- **No app reads another's entries, or its own.** An app learns of its own
  transactions only from its own calls' results, as now.
- **What the page must say.** The list is of this device's dock only.
  Transactions signed on another device, at an app's own address, or in a
  terminal are not in it. The chain's own history, where the account keeps
  one, lists every transaction that cost something, from anywhere, but not
  which app proposed it; shown beside the device's list, a row with no app
  beside it is one of those.
- **The terminal client.** I found no such record in `rust/clpsi` (searched
  its sources for a log, journal or history of what it signed; read, not
  exhaustively). It would keep its own or none: to decide.

**The Resources page, as a text mock** (a new section under what is there):

    Transactions from this device                       i
    Signed in the dock on this device. Not from other devices,
    an app's own tab, or a terminal.

    Symbols      3 transactions    Trusted: asks nothing   [Ask me again]
      today 14:02   buy "GOLD"          block 8,112   -1.2500 PSI disk
      today 13:58   create symbol       block 8,090   cost not recorded
      Dec 8         buy "ABC"           refused: not enough balance
    Wallet       12 transactions   Asked each time
      today 14:01   send 5 PSI to bob   block 8,104   no disk cost
      ...                                              [Show older]
    Bridge       0 transactions    Never allowed to publish

### (F) Settings in the dock: each app's level, and what it did

The owner's words of 12-09: "a settings tab in the dock, within settings you
can see all the apps you have authorized and the permissions associated with
them including: 1. blocked 2. read access (default) 3. write access (ask on
first write) 4. background write requests. Then we can see for each app: 1.
transactions initiated by app 2. actions involving that app". Not built.
This replaces the Resources page as the main place for (E): Resources shows
costs and links here.

**Four levels, for an account and an app, in order.**

| Level | What the app may do in the dock | How it is reached |
|---|---|---|
| Blocked | Nothing: not opened as the person, no queries, nothing signed. Pressing it shows one line, "You blocked <App>.", and a link to Settings | set in Settings |
| Read (the default) | Opens; reads as the person; nothing signed. A write raises the dock's question | the first press in the dock's list |
| Write | Its page IN FRONT may have its transactions signed | the dock's question with "don't ask me again" ticked, or set in Settings. "Allow this one" without the tick signs that one and leaves the app at Read |
| Write in the background | Also when it is not in front | set in Settings, or by a second question of its own; never by the first |

**Where each level is checked.** The level is a record in the supervisor's
own store, written only by the supervisor's frame on a message from the
dock's origin on the dock's own channel. Checked in three places, all in the
supervisor's frame, none in the dock's page alone:
- when the dock opens a channel as an app's view (`host/frame.ts`, `enter`):
  Blocked gets no channel, so no query and no call;
- in the check before the key (`host/consent.ts`): below Write, refused
  unless there is a yes for this one transaction;
- at the same check: Write but not in the background is signed only if the
  app is in front.
A framed app's page is another origin: it cannot read the supervisor's
store, and a message it sends the supervisor's frame is seen with its own
origin and is not the dock's (`host/frame.ts:410`, `:431-436`). The dock's
own page also blocks (it makes no frame for a Blocked app) but that is a
courtesy; the record is what holds.

**CANNOT AS STATED: "in front" is the dock's word, at one moment.** The
supervisor's frame cannot see which frame the person is looking at. The dock
would say which app is in front; the frame would believe it, as it believes
the dock about presses. A transaction begun in front and signed a moment
after the person went elsewhere is one or the other by when the check runs.

**Two lists for each app**, both from the signing record of (E), so the
record keeps a row per ACTION:
- "Started by <App>": the transactions this app's page proposed, each with
  its actions (service · method, and which app's plugin added each), the
  result, and the cost where known.
- "Actions of <App>": every action of this app's service in any transaction
  this dock signed, whoever started it, with the starting app named. A
  wallet transfer inside a transaction the Bridge started is listed under
  Wallet here, "started by Bridge".
- The Terminal: a transaction a screen in the Terminal proposed is listed
  under the app whose screen it was, marked "in the Terminal"; that app's
  level is the one that applies, and the question names that app.

**CANNOT AS STATED: "what it was in the app's own short words".** Nothing a
plugin hands the supervisor says what a transaction is in words: an action
arrives as a service, a method and packed bytes. The lines would read
service · method, until plugins describe their actions: (G).

**Fuel on each line: not yet.** As in (E): the figure exists for every
transaction (the payer's `Billed` record) but does not reach the dock's
entry today; the node's reply also carries the transaction's id, which the
supervisor drops (`packages/user/Supervisor/ui/src/supervisor.ts:90-100`).
Both are in `TX-STATUS.md`. Until then a line says "cost not recorded".

**The tab is the dock's own page**, not a framed app: it asks the
supervisor's frame on the dock's own channel. No app can read any of it;
the rule in (E) that let Resources read the record is not needed and is
dropped.

**The Settings tab, as a text mock.**

    Settings  ›  Apps                                   as alice, on this device

    App         May                      Last used
    Wallet      Publish                  today 14:02        ›
    Symbols     Read only                today 13:58        ›
    Bridge      Publish, also unseen     Dec 8              ›
    Favor       Blocked                  never              ›

    Settings  ›  Apps  ›  Symbols

    What Symbols may do as alice                               i
      ( ) Blocked           It cannot open as you here.
      (•) Read only         It opens and reads. It asks before publishing.
      ( ) Publish           It may publish while you are looking at it.
      ( ) Publish, also unseen   Also while another app is in front.
    Publishing uses your fuel.

    Started by Symbols (3)
      today 14:02   symbol · buy            applied, block 8,112   cost: 1.2500 PSI disk
                    tokens · transfer  (added by Wallet)
      today 13:58   symbol · create         applied, block 8,090   cost not recorded
      Dec 8         symbol · buy            refused: not enough balance

    Actions of Symbols in any app's transactions (4)
      today 14:02   symbol · buy            started by Symbols
      today 13:40   symbol · map            started by Wallet
      ...                                                    [Show older]

    Only what this dock signed on this device. Not other devices, an app's
    own tab, or a terminal.

### (G) Each item described by its plugin, and a notification for each transaction

The owner's words of 12-09: "any time a transaction goes through the
network, a notification should be sent to the browser that includes the app
name/icon, also the client-plugin.wasm should provide the supervisor/dock a
human readable description for each item in each transaction that it is
responsible for." Not built.

**Descriptions.**

- **Where.** A plugin adds an action in three calls today, none of which
  takes words (`rust/psibase_client_plugin/src/host.rs:566`,
  `Transaction::add(method, data)`; and `SharedTransaction::add` and
  `add_allowed`, `:664-700`). Proposed, the same three with one more
  argument, required:

      Transaction::add(method, data, says)
      SharedTransaction::add(method, data, says)
      SharedTransaction::add_allowed(method, data, how, says)

- **The bound.** `says` is 1 to 120 characters of plain text: letters,
  digits, spaces and ordinary punctuation. No line break, no control or
  direction-changing character, no markup, no `://`. One that breaks the
  bound fails the call (a plugin's fault, found by its own tests), so no
  transaction is built with it.
- **An action with none.** With the argument required there is none: the
  call does not compile until each line is changed, which is the one pass
  below. (The other choice, optional and shown as service · method when
  missing, keeps old plugins working and lets an app say nothing.)
- **Whose words.** A plugin describes only the actions it adds itself. The
  broker already stamps which app's plugin added each action
  (`host/consent.ts:38-41`), so the host knows whose words each line is
  without being told.
- **How the two are told apart on screen.** Every line has two parts, always
  in this order and never merged: what the HOST knows, in the dock's own
  type (the adding app's icon and name, and service · method); then what the
  PLUGIN says, in quotation marks after "<App> says". A plugin that lies
  about its own action has lied in its own name, beside the true service and
  method. The dock never prints a description without the quotation marks
  and the name.
- **Fuel.** The fuel refill at the head of a transaction is the host's own
  pinned shape (`host/consent.ts:87-110`): the host describes it itself.
- **Used by:** the dock's first-write question, the signing record, the
  Settings lists and the notification.

**The call sites, for the one pass** (lines that add an action, counted by a
search for `.add(` and `add_allowed(` in each client plugin's sources; a few
may be other `add`s):

| Plugin | File | Lines |
|---|---|---|
| Wallet | `packages/user/Tokens/client-plugin/src/plugin.rs` | 12 |
| Resources | `packages/system/VirtualServer/client-plugin/src/lib.rs` | 8 |
| Symbols | `packages/user/Symbol/client-plugin/src/lib.rs` | 7 |
| Exchange | `packages/user/Exchange/client-plugin/src/act.rs` | 5 |
| Files | `packages/user/Ipfs/client-plugin/src/lib.rs` | 4 |
| Bridge | `packages/user/Bridge/client-plugin/src/lib.rs` | 3 |
| Relay | `packages/user/Relay/client-plugin/src/lib.rs` | 3 |
| Nft | `packages/user/Nft/client-plugin/src/lib.rs` | 2 |
| Sites | `packages/user/Sites/client-plugin/src/lib.rs` | 2 |
| Profile | `packages/user/Profiles/client-plugin/src/lib.rs` | 1 |

Also the test plugin (`rust/clpsi/tests/echo-plugin`) and the broker's pinned
list (`rust/psibase_broker/tests/allowed_sites.rs`). Favor has no client
plugin and adds nothing this way.

**Notifications.**

- **For every transaction the dock submits:** the proposing app's icon and
  name, the lines as above, and the outcome: sent; applied (the block);
  refused, with the reason. Shown as a small stack at a corner of the dock,
  not over an app's controls; kept in a list reached from the header. It is
  the signing record of (E), shown as it is written.
- **The browser's own notification**, where the person allowed it for the
  dock's page, when the dock's tab is not in front. Asking the browser for
  that permission takes a press, in Settings.
- **A notification only tells.** It has no control that approves, allows or
  signs anything; pressing it opens the record.
- **CANNOT AS STATED: "any time a transaction goes through the network"** for
  transactions the dock did not submit (another device, an app's own tab, a
  terminal). The node pushes to the browser on one socket
  (`host/events.ts:1-21`): each subscription is ONE SERVICE's query,
  followed by that service's own events. Nothing on it says "a transaction
  of this account was applied", and nothing carries the proposing app. What
  the wallet's live history shows is the wallet service's own events,
  delivered because the wallet's plugin subscribed. So for a transaction
  from elsewhere the dock could show only what a subscribed plugin's service
  reports of it ("Wallet: 10 PSI left your balance"), for apps that are open
  in the dock, with no proposing app and no item descriptions. An
  account-wide feed would be a new thing on the node.

**The question, with descriptions** (a first payment from a new app; the
wallet's own page has already been answered, see (B)):

    Symbols wants to publish a transaction as alice. It uses your fuel.

      S  Symbols   symbol · buy        Symbols says: "Buy the symbol GOLD"
      W  Wallet    tokens · transfer   Wallet says: "Send 5.0000 PSI to symbol"

    [ ] Don't ask me again: I trust Symbols
    [ Allow this one ]   [ Not now ]

**A notification:**

    S  Symbols                                   applied · block 8,112
       symbol · buy        Symbols says: "Buy the symbol GOLD"
       tokens · transfer   Wallet says: "Send 5.0000 PSI to symbol"

    W  Wallet                                    refused
       tokens · transfer   Wallet says: "Send 500 PSI to bob"
       The network said: not enough balance

### What each party can do

| | Before any press | After the press in the list (A) | After "Allow this one" | After "Don't ask again" |
|---|---|---|---|---|
| The app's page in the dock | not loaded | loads; knows the account; reads its own service as the account | one transaction of its own actions signed | its own actions signed unasked, in the dock |
| The app's own service | sees nobody | answers the account's own queries | receives that action | receives actions |
| The app at its own address | sign-in round | **signed in; signs its own actions unasked** unless (C) is closed | same | same |
| Another app's actions | no | only by that app's own plugin and page | same | same |
| An account-control service | no | no | no | no |
| A site not in the list | own tab, ordinary sign-in | same | same | same |

### Open points (each would be one switch in the build)

1. Unchecked box: one transaction, or until the app's page is closed.
2. Whether "trust" covers what the app does when it is not in front.
3. Whether the question exists on an app's own host (see (C)).
4. The order of the two questions for a first payment (see (B)).
5. Whether "in front" at the moment of signing is enough for Write (see (F)).
6. Whether a description is required of every plugin at once, or optional
   for a time (see (G)).
7. Whether transactions from elsewhere should notify, with only what an
   open app's service reports of them (see (G)).

### What is built toward it, and what is not

Built on `claude/dock-apps-framed`, not landed, for the tightening landing:
the dock frames only listed apps; the supervisor's frame answers "is this app
entered as the dock's account" from its own record and serves a dock channel
only then; the approval page is raised only for the app in front and takes no
press for 1.2 s. Under (A) "entered" would be made by the press instead of the
round; the check stays the same. NOT built: the login on a press, the
publish record, the dock's question, the list to take it back.

---

## Part E. The dock as a page of the supervisor's origin

Decided by the owner on 12-10: the dock becomes a page of the supervisor's
own origin, built as one core with two entry pages. This part says what that
changes, from the code on head `7392dbdeff`. NOT BUILT. Every point I am not
sure of is marked **OPEN**; a point not so marked is read from the code, not
run.

### The shape

- **One core:** the broker, the plugin runner, the signing rules, the
  session and the link to the vault. It has a small PRESENTER interface for
  the four things that differ: showing another app's approval page; asking
  the first-write question; telling of a transaction; saying who the account
  is.
- **The headless entry page** (today's `/host.html`): the core with a
  presenter that draws nothing. It tells the app's page "this needs the
  user" and the app's page goes there, as today. An app on its own host
  behaves exactly as now.
- **The dock entry page:** the core with a presenter that draws (the frame
  on top, the bar, later Settings and notifications). Each app's frame in
  the dock speaks straight to its parent, and its parent IS the core.
- **The mode is which page was loaded, never a parameter.** The dock page
  refuses to run in any frame. The headless page never draws.

### Before and after, point by point

**1. Who names the calling app.**
- *Before:* two origins. The dock's page (`home`) holds a hidden frame of
  the supervisor and tells it, in a message, which app each channel is for
  (`dock/carry.ts:126-134`). The supervisor's frame believes that word
  because the message's origin is `home`'s (`host/shell.ts:77`, `:89-95`).
  So the supervisor trusts a NAME, and a page at that name.
- *After:* one origin. The core made each app's frame itself and reads which
  frame a message came from (`event.source`) and the origin the browser
  reports for it. Nobody tells it the app. The allowance "a page of `home`
  may name the app" is deleted, with `carry.ts` and the dock branch of
  `host/consent.ts`.
- *What a hostile app, site or link can do:* before, anything that could
  put its own page at `home.<network>` could open a channel as any app and
  have that app's own actions signed (Part B, entry 3). After, there is no
  such page to take: the only origin that can speak as "the dock" is the
  supervisor's, which already holds every session. A framed app still
  cannot name another app: it is known by its window. **OPEN:** a framed app
  that navigates ITS OWN frame to another origin keeps the same window; the
  core must go by the origin of each message, not by the window alone, and
  must drop a frame whose origin is no longer the app's. That is so in the
  dock today (`dock/main.ts:428-430`); it has to stay so in the core.

**2. What holding the account `home` gives.**
- *Before:* everything the dock can do. `home` is trusted by name in three
  places: the http service lets its pages ask any app's host for a frame's
  document (`http:460`, `:720-741`); nine apps' policies let it frame them
  (Part B, entry 2); the supervisor's frame lets it name any app. Whoever
  can change the files of the account `home` holds that. On a network
  installed from a default set the name is reserved to the installer
  (Part D, 15); on one that did not install the reserved names anyone could
  register it.
- *After:* nothing. `home` is an ordinary account; its site is a redirect or
  is gone. The power moves to the supervisor's account, which already had
  all of it: whoever can change the supervisor's files could already sign as
  anybody.
- **OPEN:** who can change the supervisor's files on a running network (who
  controls that account, and by what); I did not read it. The change does
  not add a holder of power, but it makes that one account's files the
  whole of the trust for the dock too.

**3. Who may frame what.**

| | Before | After |
|---|---|---|
| An app's page | itself and `home` (`frame-ancestors 'self' home.{{root}}`, nine apps and Resources) | itself and the SUPERVISOR's host. The same files change, one word each |
| The dock page | nobody (`packages/user/Home/postinstall.json:8`, `'none'`) | nobody: `frame-ancestors 'none'` for the dock page's path on the supervisor's site, and the page itself refuses to run when it is not the top window |
| The headless page (`/host.html`) | any page of this network (`packages/user/Supervisor/postinstall.json:34-35`) | the same: every app's page on its own host still frames it |
| The dock's small opener frame | the dock's own origin | the supervisor's own origin (`'self'`) |
| The sign-in and switching pages | nobody | nobody; and now the dock is the same origin as they are (point 6) |

- *What a hostile site can do:* it cannot frame the dock page, before or
  after. It can frame the headless page only if it is a host of this
  network, as now.
- **A NEW EXPOSURE, to be decided:** every app names the supervisor's HOST in
  its policy, not one path. So any page of the supervisor's origin may then
  frame any of those apps: the sign-in page, the switching page, the legacy
  supervisor's own page. They are the network's own code, but it widens "who
  frames an app" from one page to an origin. A content policy cannot name a
  path of the framing page. **OPEN:** whether that is acceptable, or the
  apps' own pages should also check, in script, which page frames them
  (they cannot read a cross-origin parent's address; they could ask it).

**4. What the node serves, and which rule changes.**
- *Before:* `home`'s site, with every unknown path answered by its one page
  (`packages/user/Home/postinstall.json`, `enableSpa`), and public
  (`setPublic`). The http service's exception for `home`
  (`packages/system/HttpServer/src/HttpServer.cpp:460`, `:720-741`).
- *After, the files that change:*
  - `packages/system/HttpServer/src/HttpServer.cpp`: the constant
    `dockApp = "home"` and the `dockFrame` exception go. Requests from the
    supervisor's host to an app's host are already let through as a trusted
    source (`trustedSource`, `:548-551`), so a frame's document asked for by
    the dock page needs no exception at all. **OPEN:** that rule lets the
    supervisor's pages ask an app's host for ANYTHING, which they already
    may; the dock page inherits it. Whether the dock page should be held to
    frame documents alone, as `home` was, is a choice: holding it would
    need the http service to tell the dock page from the supervisor's other
    pages, by path of the Referer, which it does not do today.
  - `packages/user/Supervisor/postinstall.json`: a policy for the dock
    page's path (`frame-ancestors 'none'`, and `frame-src` for the apps'
    hosts, which the headless page's policy does not have).
  - each app's frame policy: `home.{{root}}` becomes the supervisor's host
    (the ten files of Part B, entry 2, and `VirtualServer`'s).
  - `packages/user/Home`: the package becomes a redirect to the dock page,
    or is removed from `DevDefault` (`CMakeLists.txt:1315-1325`, `:1894`).
  - `packages/user/CommonApi/common/packages/common-lib/src/dock.ts`: the
    library decides "am I in the dock" by the browser's list of ancestors
    naming `home` (`DOCK_APP`); that becomes the supervisor's host AND must
    still tell the dock page from any other page of that origin framing the
    app. **OPEN:** the browser's list gives origins, not paths; the page
    would have to rely on the dock's first message as well.
- **OPEN, and it decides the addresses:** how the node serves
  `/@<app>/<path>` on the supervisor's host. A site's "one page for every
  unknown path" is one page for the whole site, and the supervisor's site
  already has pages of its own (`/host.html`, `/sign-in.html`, `/index.html`
  the legacy supervisor). Either the dock's addresses take another form
  (a fragment after one fixed page, which needs no serving rule: TAKEN, as `/dock/#/@app/path`, see F4 below), or the sites
  service gains "unknown paths under this prefix get that page"
  (`packages/user/Sites/src/Sites.cpp`), or the supervisor's site turns its
  fallback on and the fallback page is the dock's. Not chosen.
- **OPEN:** the supervisor's site is exempt from the rule "no page without a
  session" (`gateExempt`, `http:336-338`), so the dock page loads for
  somebody not signed in, as `home`'s does today by being public. I did not
  check every file the dock page loads against that exemption.

**5. Storage, and Safari.**
- *Before:* the dock's page is at `home`; the supervisor's frame inside it
  is another origin. Where the browser keeps a framed origin's storage apart
  for each top-level page (Safari, Firefox), that frame does not see what
  the sign-in page wrote at the supervisor's origin; it is seeded through
  the vault for the dock's own entry and knows nothing of any other app's
  (Part D, 11).
- *After:* the dock page is TOP-LEVEL at the supervisor's origin. Its
  storage is first-party in every browser, and it is the same storage the
  sign-in and switching pages use, since they are top-level pages of the
  same origin: the device's record of accounts and of who each app is
  entered as (`sign-in/device.ts:295-304`), the key store's sealed records
  (`host/session-reader.ts:1-34`), the standing-permission records
  (`host/vouches.ts`), the outside-hosts list, the floor records. So in the
  dock the supervisor can read "is this app entered as this account" in
  Safari too. That removes the reason the entry check was held (point 9).
- *What a framed headless supervisor sees under partitioning:* unchanged.
  An app on its own host still frames `/host.html`, and in Safari that frame
  still has storage of its own for that app's top-level page, seeded as
  today. The two modes then differ in what they can read: the dock sees
  every record, the headless frame only what its partition was given. The
  shared core must not assume a record is readable; it asks its storage, and
  "cannot read" stays "refuse", as now.
- **OPEN:** the vault. The dock page will frame the vault as the supervisor's
  frame does today, but one level higher (a child of a top-level page of the
  supervisor's origin, not a grandchild under `home`). In Safari the vault's
  frame is then partitioned under the supervisor's site, the same partition
  the sign-in page's vault frame has. Whether the keys placed there at
  sign-in are then simply present, with no seeding step, I believe but did
  not run. Safari needs a real browser.
- **OPEN:** what an app's frame in the dock can reach of that storage:
  nothing by the browser's rules (it is another origin), provided no page of
  the supervisor's origin hands it anything. The dock page's script is then
  the whole of that guarantee, as the supervisor's is today.

**6. The dock page shares an origin with the sign-in pages.**
- *After only.* A script running in the dock page can open or read whatever
  any page of the supervisor's origin can: the same storage (point 5), and
  same-origin windows. Before, a fault in the dock's page could ask the
  supervisor only what the supervisor allowed `home`; after, a fault in the
  dock's page IS a fault in the supervisor. The dock page draws text that
  comes from apps (titles, names, routes, later plugins' descriptions).
- What bounds it today and must carry over: the dock's policy allows no
  inline script and no script from elsewhere
  (`packages/user/Home/postinstall.json:8`), and it sets every app-supplied
  string as text, never as markup (`dock/main.ts`, "Everything here is the
  dock's own words, or an app's cut short and set as text"). **OPEN:** that
  is a property of code that will be rewritten as a presenter; it needs a
  test that feeds markup through every string an app can supply.

**7. An existing link to `home.<network>/@app/...`.**
- *After:* `home`'s site answers with a redirect to the same address on the
  supervisor's host (or the form chosen in point 4). A link kept from before
  works with one more hop. If the `home` package is removed outright the
  link breaks; there are no networks whose links must be kept, so that is a
  choice, not a constraint.
- The list-only rule of the tightening holds unchanged: an address naming an
  account that is not one of the listed apps gets a line and a link, no
  frame.
- *What a hostile link can do:* what it can do today after the tightening:
  open a listed app at a path of the link's choosing. **OPEN:** under the
  owner's rule in Part C a first press enters an app; an address is not a
  press, and that distinction is now made by the core, not by a second page.

**8. The Terminal's narrower rule.**
- *Before:* the Terminal's page may name the app a channel is the view of,
  by origin (`cli`), and gets only that app's own actions signed
  (`host/shell.ts:1-47`). In the dock its channels are marked by the dock's
  word and get the dock's session with that narrower rule
  (`host/consent.ts:450-457`).
- *After:* the allowance for `cli` stays as it is for the Terminal on its
  own host (the headless page). In the dock, the core knows a frame is the
  Terminal's because it made that frame for `cli`; the mark is no longer a
  word in a message. The narrower rule is the same rule.
- **OPEN:** the Terminal is the one framed page that still names another
  app (the one whose screen it carries). After the change it is the ONLY
  place where an app's name comes from a message. It should be written as
  its own small case in the core, with its own tests, not as a remnant of
  the dock's allowance.

**9. The held entry check (`claude/dock-entry-wip`).**
- It was held because in Safari the supervisor's frame inside `home` could
  not read whether an app was entered (Part D, 11). After the change the
  core in the dock page reads the supervisor's own first-party storage, so
  that reason is gone.
- Is it still needed: YES in substance, not in that form. The rule it
  enforces ("in the dock an app acts only if THAT app is entered as that
  account", restoring the rule before the dock) is still wanted until the
  owner's rule of Part C replaces "entered by a round" with "entered by a
  press, and asked before the first transaction". Its code is written
  against the two-origin shape (a question the dock asks the supervisor's
  frame); in one core it is a plain read at the point where a frame is made
  and at the signing check. To be rebuilt in the core, not merged.
- (Settled: it lands with the move, in the core: F7. Entering an owning app
  silently for its approval page is decided in Part C, (A2), and is built
  after the move.)

### After the design book's attack on this part (12-10): what the design takes

Seven findings, each folded into the design, and four things established by
reading code (read, not run).

**F1. A drawing fault in the dock page is worth more after the move.** It is
then in the supervisor's origin, which decides what the vault is asked to
sign (see "Who signs", below): account-control actions, a session at every
app's host, the device's whole record.
- **DECIDED by the owner (12-10): no sandboxed frame for app text.** Each app
  is responsible for its own display and for its own words about its own
  actions. So:
  - an app's plugin authors the words for its own actions and answers for
    them;
  - wherever a person DECIDES about an app's action, that app's OWN page
    draws it, as today: nobody but the owning app asks;
  - where the dock shows an app's words (a name, a description in a record
    or a notification), it shows them as PLAIN TEXT under that app's name
    and icon: never reworded, never as markup. Set as text only; a cap on
    length; no control characters and no direction-override characters;
    icons as plain images;
  - the dock page's policy has no inline script and no inline style, and
    turns on trusted types where the browser has it: a net, not the defence;
  - a test feeds hostile strings through every place app text is shown.
- (Considered and not taken: drawing app text in a sandboxed frame.)

**Who signs: the vault, at the supervisor's word (the owner's correction,
12-10).** Earlier text of this note called the supervisor "the origin that
signs". It is not. The keys are in the VAULT's origin, and a fault in the
supervisor's origin cannot take them. But the vault signs what the
supervisor sends it, so a fault in the supervisor's origin can have
anything signed for as long as it lasts.
- *Read from the vault's code:* the vault's frame takes messages from the
  supervisor's origin and nobody else, and "takes Supervisor's word for
  which service is calling and for which account. That is the one thing the
  vault trusts Supervisor for" (`packages/user/Vault/ui/src/frame.ts:1-15`).
  What it is asked to sign is a 32-byte DIGEST and a public key (`ks/sign`,
  `packages/user/Vault/ui/src/keystore.ts:289`, `:348-353`): it does not
  see the transaction, so it cannot know that an action changes an
  account's keys.
- *Does the vault ask the person itself for anything today?* Two things,
  neither at signing: its own page asks whether an app may use an account,
  when the sign-in page went on by itself (`/grant.html`), and a passkey is
  used from the vault's page, which is the browser's own prompt. For a
  signature it asks nothing.
- **AN OPEN PROPOSAL, not a decision:** the vault asks, in its own page,
  before signing an account-control action. It would need the vault to be
  handed the transaction and not its digest, to read the actions itself,
  and a page of its own for the question.

**F2. The weakest framable page of the supervisor's origin bounds the
dock.** From `packages/user/Supervisor/postinstall.json`: `/index.html` (the
legacy supervisor), `/signed-in.html`, `/arrive.html`, `/outside.html` and
`/host.html` all allow framing by any page of this network, and
`/outside.html` has `connect-src https:`. Where same-site frames are not
kept apart they share the dock's storage.
- **The design takes:** `/outside.html` moves to a host of its own,
  `outside.<network>` (AGREED by the owner, 12-10; it is the one page that
  talks to arbitrary hosts). It is its own later task, NOT part of the move
  of the dock, and comes before the permission records and the signing
  record live in the supervisor's store; `/index.html` is removed when
  nothing needs it (see (iv) below: something still does); of the rest, only
  `/host.html` must be framable by apps at all, `/signed-in.html` by any
  page that asks "is this browser signed in" (the page library's quiet
  check), and `/arrive.html` **OPEN** (I did not read who frames it).
- **This comes BEFORE the trust records and the signing record live in that
  store.**

**F3. Framing widened to an origin: closed on the framing side.** A hostile
top-level page cannot use it: `frame-ancestors` is checked against every
ancestor. What remains is the supervisor's own other pages framing an app.
**The design takes:** ONLY the dock page's policy has `frame-src` for the
apps' hosts; every other page of the supervisor's site loses it (today the
site-wide policy and several pages have `frame-src` wider than they need:
to be narrowed page by page). An app's page is then framed, within that
origin, by the dock page alone: which also answers how an app tells the
dock page from another page of that origin. It need not: no other can frame
it.

**F4. The address form: `/dock/#/@app/path` (the owner's answer, 12-10).**
The file is `/dock/index.html`, with its own policy. One file, one policy,
no serving rule, and the app and its route are kept out of the request to
the node.
- *How it is served.* The sites service, asked for a path that is no file,
  tries that path as a directory and serves its `index.html`
  (`packages/user/Sites/src/Sites.cpp:528-533`); the policy follows the file
  served (below).
- *`/dock` without the slash.* The same lines serve `/dock/index.html` for
  it too, AS `/dock`: the node answers with the page, it does not redirect
  to `/dock/`. The page then runs with `/` as the directory of its address,
  so a RELATIVE asset path breaks there: `assets/main.js` is asked for as
  `/assets/main.js`, not `/dock/assets/main.js`, and the small opener frame
  the same. Three ways to close it, one to be taken when the page is built:
  the dock page's assets and frames are referenced by absolute paths
  (`/dock/assets/…`); or the page's first act at `/dock` is to replace its
  address with `/dock/`; or the sites service redirects a directory asked
  for without its slash (a change to it). **OPEN:** which; and that the
  policy set for `/dock/index.html` is the one sent for `/dock` too (it
  should be, since it is the file's: read, not run).
- *Established (ii):* the sites service picks the content policy by the
  FILE SERVED, not the request's path: the policy is a field of the content
  row, else the site's, else the default
  (`packages/user/Sites/src/Sites.cpp:659-668`; set per file by `setCsp`,
  `:893-912`). A page served in place of a missing file carries that page's
  own policy (`:636-657`). So a fallback would not lose the policy; but the
  supervisor's site has one fallback page for the whole site, and the
  fragment form needs none.
- *What it does to links:* `home.<network>/@app/path` redirects to
  `supervisor.<network>/dock/#/@app/path`. A fragment is not sent to the
  node, so the redirect must be made by a page's script at `home`, not by
  the node; or old links are let go.
- *What it does to the back button:* the dock moves the fragment as the app
  in front and its route change, with the history API, as it moves the path
  today (`dock/main.ts`, `pushState` and `popstate`). A change of fragment
  does not reload the page. A framed app's own history entries are the
  tab's, as today. **OPEN:** whether a fragment change made by typing in the
  address bar is handled as `popstate` is; it needs `hashchange` too.

**F5. Whoever opened the dock's window keeps a handle on it.** A page that
opened the dock (or was navigated from) can post messages to it.
- **The design takes, structurally:** the core in dock mode takes requests
  ONLY from frames it made, and does not also run the headless way of
  hearing (the parent window, the app read from the message's origin). In
  the code this is already the shape after step 2a: the core attaches no
  listener; each entry page supplies exactly one
  (`host/headless-listener.ts` for the headless page; held by a test that no
  other file imports it).
- A cross-origin-opener policy on the dock page, of the kind that still
  keeps the windows the dock opens itself. *Established (iii):* the sites
  service sends three headers of its own for a file (`ETag`,
  `Content-Security-Policy`, `Cache-Control`;
  `packages/user/Sites/src/Sites.cpp:686-701`) and has a per-path setting
  for the policy alone. It CANNOT send a cross-origin-opener-policy header
  today. That header cannot be set from the page. **So this needs a change
  to the sites service** (a per-path header, or this one header as a
  setting). NOT DECIDED and not part of the move (the owner, 12-10): the
  must-have is the structural rule above, which is in the core.
- The dock page's `frame-src` for its own origin names the exact path of its
  small opener frame.

**F6. The address bar reads the supervisor's host over an app's content.**
An app can draw a look-alike of the sign-in page or of an approval under
the genuine address. **Design rule:** nothing the person must trust is drawn
in an app's area, and the approval frame on top is kept visibly apart from
it (its own bar, in the dock's chrome, which an app cannot reach). The
sign-in rounds stay top-level pages of their own, never drawn inside the
dock's stage. **OPEN:** a person cannot be made to notice the difference;
this bounds what the dock itself does, not what a person believes.

**F7. The entry check lands WITH the move, in the core.** Not as a later
step: the dock page of the supervisor's origin never frames an app that is
not entered as the account, from its first version.

**WHO MAY CHANGE THE SUPERVISOR'S FILES: THE DESIGN (the owner's answer,
12-10).** The account `supervisor`, like the vault and the other critical
system accounts, needs TWO THIRDS OF THE PRODUCERS to upgrade. That is the
intended design. Head does not do it (next paragraph): **a gap that must be
closed before a real network.**

**DECIDED by the owner (12-10): the wallet, nft, symbol, the bridge and the
relay are in the class.** By their accounts in the packages, each with the
account that serves its queries:

| Package | Accounts |
|---|---|
| Tokens (the wallet) | `tokens`, `r-tokens` |
| Nft | `nft`, `r-nft` |
| Symbol | `symbol`, `r-symbol` |
| Bridge | `bridge`, `r-bridge` |
| Relay | `relay`, `r-relay` (and its verify service `verify-rly`, with the verify services below) |

The rest of the class, as far as the packages show. **A PROPOSAL, to be
corrected by whoever knows each service:**

| Account | Why it is in the class |
|---|---|
| `supervisor` | decides what the vault is asked to sign; the sign-in, switching and (after this part) dock pages |
| `vault` | holds the keys |
| `common-api` | serves `/common/*` on EVERY app's host: the entering page, the routes that set a host's session, the page library every app loads |
| `http-server` | decides what is served to whom, and who a request is from |
| `sites` | serves every site's files and policies, the supervisor's among them |
| `transact`, `r-transact` | runs transactions; issues and reads sessions |
| `accounts`, `auth-sig`, `auth-delegate`, `auth-dyn`, `auth-any`, `auth-none`, `auth-recover`, `credentials` | who may act as an account |
| `verify-k1`, `verify-r1`, `verify-br1`, and the other verify services | what a valid signature is |
| `setcode`, `staged-tx`, `packages`, `producers` | what code runs, and how any of this is changed |
| `host`, `dyn-ld` | the supervisor's own plugins (login, the host's cookies), and which service provides each plugin a page loads |
| `virtual-server`, `cpu-limit` | billing and the limit on a transaction's time |
| `cli` | the terminal page: admitted by name to speak for any app (narrowly) |
| `x-admin` and the other `x-` services | the node's own |
| `home` | today, for as long as it is trusted by name; not after this part |

Not in it: the other apps (Files, Exchange, Contacts, Profile, Favor, and
any app a network adds): each is trusted for its own service only.

**Established (i): who controls the supervisor's files TODAY, and what pins
them.** A site's files and policies are rows of the sites service written
by the account itself as sender (`Sites.cpp:893-912` for the policy). So:
whoever can authorize as the account `supervisor`. A package's accounts are
created owned by the account that installs the package
(`rust/psibase/src/package.rs:961`), so that is the installer (on a
development chain, the account that booted it). The packages service
records what was installed, with its owner and a manifest
(`packages/user/Packages/include/services/user/Packages.hpp:104-116`), and
a published package has a hash (`:45-71`). **I found nothing that checks a
file being served against a recorded hash:** the record says what was
installed, it does not pin what is served. **OPEN:** whether the installer's
authority on a production network is a single key or the producers; the
design above says it must be two thirds of the producers for the accounts
in the class. **OPEN:** by what mechanism (the accounts' authority set to
the producers' at installation; a pin of each served file to the installed
package's hash; both), and what an upgrade of the supervisor's page then
looks like in practice.

**Established (iv): what still uses `/index.html` of the supervisor.** The
legacy supervisor's frame, loaded at the supervisor's root by the page
library's older module (`lib/supervisor.ts:109-113`), which is used by
`packages/shared-ui` (its hooks and library, on the legacy path) and by
Favor (`packages/user/Favor/ui/src/api.ts`). So it cannot be removed until
those are off it.

**Added to the open list below:** who writes the dock's list of apps (today
a file compiled into the page, `rust/psibase_client_plugin/apps.txt`; it
decides which accounts the supervisor's dock page will frame).

### What does NOT change

- An app on its own host: the headless page, its messages, its partitioned
  storage in Safari, the round through the sign-in page.
- The signing rules for an app's own page (Part A, A4).
- What the node serves an app's host, and to whom (Part A, A3), except the
  one exception for `home` that goes.
- The three findings at the top of this note, for listed apps, until the
  entry check or Part C's rule is in the core.

### What I am not sure of, gathered

1. Who controls the supervisor's account's files on a running network (2).
2. Widening "who frames an app" from one page to the supervisor's origin (3).
3. Whether the dock page should be held to asking apps' hosts for frame
   documents only (4).
4. The form of the dock's addresses and the serving rule for them (4).
5. Whether everything the dock page loads is served to somebody not signed
   in (4).
6. How an app's page tells the dock page from another page of the same
   origin framing it (4).
7. The vault's frame one level higher, in real Safari (5).
8. App-supplied text as text in the new presenter, proven by a test (6).
9. The Terminal as the one remaining case of a named app (8).
10. (Settled by F7: the entry check lands with the move, in the core.)
11. All of it is read, none run: the shape does not exist yet.
12. Who writes the dock's list of apps (F7).
13. (Settled: no sandboxed frame for app text; plain text under the app's
    name, with a test.) Trusted types outside Chromium (F1).
21. Whether the vault asks, in its own page, before signing an
    account-control action (an open proposal).
14. Who frames `/arrive.html` (F2).
15. A fragment changed by typing (F4).
16. The sites service cannot send a cross-origin-opener-policy header; it
    needs a change (F5).
17. The gap between the design (two thirds of the producers to change a
    critical account's files) and head (the installing account; nothing pins
    a served file): the mechanism, and the list of accounts, which is a
    proposal.
19. `/dock` without its slash: which of the three ways (F4).
20. (Settled: the wallet is in the critical class, with nft, symbol, the
    bridge and the relay.)
18. Points 2 and 6 of this list are answered by F3, if the supervisor's
    other pages lose `frame-src` for apps' hosts.

---

## Part D. What I am NOT sure of

1. **Entry 3's finding was read, not run.** I did not build a public app or
   one entered as another account and watch its page act as the dock's
   account. The lines say it; a test should.
2. **Who may hold the account `home`.** The http service and the
   supervisor's frame trust the NAME. I did not check whether the account is
   reserved on a network that has not installed the Home package, or whether
   anyone could create it there.
3. **Whether a framed page can reach and post to the supervisor's frame as
   something other than itself.** I read that the origin is the browser's
   and a named view is refused. I did not try it in a browser.
4. **Timing the approval page under a press** (entry 4). The dock adds no
   delay. Whether the wallet's own page holds its buttons long enough I did
   not measure.
5. **Firefox and the opened window** (entry 5): measured once in a small
   experiment, not in the dock itself.
6. **Safari.** Every "kept apart" result is from Chromium made to behave
   that way. Real Safari was not run tonight.
7. **JOINED in the dock:** that the dock's session standing in for "B is
   entered as the user" is harmless rests on B's plugin having asked the
   user. That is B's plugin's word (entry 10).
8. **Part B's "before"** is today's lines read against the diff since
   `d8265c91b6`; I did not re-run the old tree.
9. **The four 12-08 changes listed last in entry 10** were not re-read.
10. **Line numbers** are of `210e831ed5` and will drift.
11. **Kept-apart browsers cannot tell the dock that an app was entered.**
    The supervisor's frame reads who an app is entered as from its own
    origin's storage (`host/session-reader.ts:1-34`; on WebKit "no answer,
    always"). A round made at the sign-in page is recorded in the sign-in
    page's storage, which the frame inside the dock does not share there. So
    a rule "the app itself must be entered" is never satisfied in the dock on
    such a browser unless the entry is made inside the dock (Part C, (A)).
    Read; the walk in that mode will show it.
12. **What a query costs.** Whether a page that only reads can run up a cost
    that matters to the account, and what bounds it.
13. **Whether an app's own actions can take the person's tokens or only
    their fuel.** An app's service runs as itself; I did not establish what a
    service can make the sender pay beyond fuel.
14. **Whether the broker can hold a plugin where it begins a transaction**
    (Part C, (B), the order of the questions).
15. **Who holds `home`.** Facts read: `home` is in the reserved names
    (`rust/reserved-names/generic-names.txt:15`), and the ReservedNames
    package is in all three default package sets (`CMakeLists.txt:1893`,
    `:1903`, `:1913`); a reserved account is owned by the installer
    (`rust/reserved-names/src/main.rs:113-116`). The Home package is in
    DevDefault only (`CMakeLists.txt:1894`). The Accounts service itself
    reserves only `x-` (`packages/system/Accounts/src/Accounts.cpp:63-66`).
    So: on a network installed from a default set nobody else can register
    `home`; whoever controls the installer's account can put a site there;
    on a network that did not install ReservedNames anyone can register it.
    Not run.
16. **`asked=1`.** The library adds it to every sign-in address it builds
    (`lib/account.ts:269-270`), pressed or not. It unlocks nothing; it only
    stops the quiet round's bounce. The one caller nobody presses for (entry
    9) no longer carries it on `claude/dock-apps-framed`.
