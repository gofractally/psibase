# Home: the dock

`home.<network>` is one top-level page of the network's own. It shows who is
signed in and the apps this network has, and runs each app's own page in a
frame under its one bar. With no app in front it shows its own landing page
(the network's name, a search field, the apps), and it leads a new account
through its welcome (decisions 21 and 22). gofractally/psibase#2444. What an app's page must do
to run here is in `../Supervisor/DOCK-APPS.md`.

## What it is

| Part | Where |
|---|---|
| The page: the one bar, its two panels, the stage, the approval panel, the notes | `ui/index.html`, `ui/src/main.ts`, `ui/src/dock.css` |
| Addresses (`/@<app>/<the app's own path>`), what is kept per account (open apps, places, a welcome in progress), fuel as one number, the welcome's steps | `ui/src/desk.ts` |
| The open apps: which are open, in what order, and the one way an app's frame is taken away (a close; an app that left the list) | `ui/src/open-apps.ts` |
| The network's panel as drawn: the open apps with their closes, Home, "Get more apps", the website | `ui/src/net-panel.ts` |
| The stars of before: the order of a home screen that was never arranged; never written | `ui/src/starred.ts` |
| The landing page and the welcome's itinerary | `ui/src/main.ts` ("the landing page", "the welcome") |
| The welcome's three pages, each its app's own | `Profiles/ui/welcome.html`, `Contacts/ui/welcome.html`, `Favor/ui/welcome.html` (and `src/welcome.ts` beside each) |
| The one supervisor for every app, what is carried to it, and the dock's own questions for its bar | `ui/src/carry.ts` |
| A window of another network: which addresses, and the small frame that opens it | `ui/src/outside.ts`, `ui/src/opener.ts`, `ui/opener.html` |
| What an app's page does differently in the dock | common-lib `src/dock.ts`, `src/client-plugin.ts`, `src/account.ts` |
| The dock as an installed app: the level and its one offer ("Improve your experience", the bar's item, the panel's row, the sheet), no network, when a new build takes over, the one call that asks the browser to keep what is stored | `ui/src/pwa.ts`, `ui/src/pwa-core.ts`, `ui/src/pwa.css` |
| How to install, shown for the browser and device in hand: the one component, and the only listener for the browser's install question | `ui/src/how.ts`, `ui/src/how.css` (which example and its steps: `ui/src/pwa-core.ts` `wayOf`, `exampleOf`) |
| The page of ways (`/ways.html`), and every claim about the ways and the desktop app's modes | `ui/ways.html`, `ui/src/ways.ts`, `ui/src/ways.css`; `ui/src/ways-core.ts` |
| The dock's service worker, and what it answers | `ui/src/sw.ts`, `ui/src/sw-core.ts`; built into `/sw.js` by `ui/vite.config.mts` (`homeWorker`); the way out of it, `ui/sw-kill.js` |
| The manifest and the icons (made from the dock's own mark by `ui/make-icons.mjs`) | `ui/public/manifest.webmanifest`, `ui/public/icons/` |
| The supervisor's side | Supervisor `ui/src/host/shell.ts`, `host.ts` (`dock-present`, `dock-dismiss`, `undecided`), `consent.ts` ("THE DOCK"); the broker's `show_others_for` |

## The rules it keeps

- **One supervisor.** The dock holds the only frame of the supervisor's host.
  An app's page speaks to its own plugin through the dock, which names the app
  by the frame it made for it, never by anything a page said.
- **Nobody navigates.** When another app's plugin needs the person's decision,
  the dock puts THAT app's own approval page on top of the app that asked and
  takes it away when it is decided. The call that asked waits, and is then
  answered.
- **The dock never asks about an app's action.** It draws a window around
  the approval page: a title bar of its own that says who wants to act
  through whom ("@A wants to act through @B", from the two accounts the dock
  and the supervisor know) and a close control, and nothing inside the page.
  The app underneath is dimmed and takes no press and no key; a press on the
  dimmed part does nothing. The × is always there and closes it undecided.
  Escape does the same ONLY WHILE THE DOCK'S OWN CHROME HAS THE KEYS (the
  title bar, where the keys are put when the window comes up): a key pressed
  inside the owning app's page is that page's, of another site, and the dock
  cannot hear it.
- **One bar, and it is the dock's alone.** It shows only what the dock and
  the supervisor know: the network, which app is open, the account (with
  its fuel as a thin line under the name), and, in a tab of a browser,
  the dock's one offer of a better way to reach the network (decision
  38: the level is the dock's own knowledge). No app puts a title, a
  breadcrumb, a section or anything else in it: nothing a frame says is
  drawn there, and there is no message by which one could ask. An app in the
  dock draws NO header of its own; where it is and its sections are in its
  own page. The bell by the account's name is the dock's own too: how many
  notices the person's apps say that this device has not shown (decision
  47). What an app writes is in the list the bell opens, never in the bar.
- **What the bar opens drops DOWN from under it**, on a phone too: the
  network's panel, the account's panel, the dock's notes ("This browser
  cannot act as <you> here yet", "<App> cannot open inside this page"),
  another app's
  approval page, the question before a window of another network. Nothing
  comes up from the bottom.
- **No app's origin holds a token or sets a session.** The dock's page holds
  neither; signing in, switching and signing out are the network's own pages,
  at the top.

## Decisions a reader of the page could not guess

Each with the alternative that was not taken.

1. **One account for every app in the dock: the dock's.** An app's page in the
   dock acts as whoever the dock is signed in as. Alternative: each app keeps
   its own account, as on its own host; then every switch of account is a
   round per app.
2. **Being signed in to the dock is enough for every app in it. No app is
   "opened as" the account** (2026-12-10; the owner: "I shouldn't have to
   sign in to every app with a redirect"). Opening an app from the bar shows
   its page at once, as the dock's account: the first time, right after an
   account is made or added, and after a switch. No note, no press, no
   visit to the sign-in page. How it is built, what it rests on and the
   threat model before and after are in "The dock's session serves every
   app", below. Alternative not taken (what this was until that day): each
   app opened once per account on a device ("Open Wallet as alice", then
   "Continue as alice" on the sign-in page: two presses and seven or eight
   addresses per app, again for every app after a switch), so that an app's
   host had a session of its own for the account before its page ran. Also
   not taken: a session cookie for all of the network's hosts; every
   account's site, listed in the dock or not, would then be told who is
   signed in whenever the person came by.
3. **The apps are behind the network's button, at the left of the bar; there
   is no column of apps.** The button (the network's name; on a phone its
   icon alone) opens a panel: THE OPEN APPS (those the dock holds a frame
   of), the one most recently in front first and the one in front marked,
   each with a close at its row's end that is always drawn (on a phone: a
   grid, Home its first cell, the close in each cell's corner); then Home,
   "Get more apps", and the network's website. With no app open the list
   is not there, and no sentence stands in its place (`net-panel.ts`).
   A CLOSE takes the app's frame away with everything the dock keeps of
   its page, by the one function that also takes away the frame of an app
   that left the account's list (`open-apps.ts` `drop`): what is on top of
   the stage for the app goes first (an approval is ended with nothing
   decided, a window of another network is closed, its question about
   another site is taken down), nothing is kept of where it was (it opens
   at its first page the next time), and if it was in front the home
   screen is shown. The panel stays open, so that several can be closed.
   The list is a thing of the page's life: it is not kept across a
   reload, nothing is written for it, and nothing runs on a clock. WHERE A
   PERSON'S APPS ARE, AND ARE ARRANGED, IS THE HOME SCREEN (the landing
   page's icons, `launcher.tsx`). The owner, 2026-12-20: "The Network
   Dropdown menu currently shows "Favorites", but it should really show
   Open apps, and the home screen is where people organize their
   favorites"; "yes, users should be able to close apps".
   UNTIL THEN the panel listed the account's "favourite" apps, starred in
   a list of every app ("Edit" / "All apps") and kept as one of the
   account's settings (`favourites`). The stars, that list and its row in
   Settings are gone ("All apps" listed the apps the home screen shows),
   and nothing writes the setting. What an account's settings hold of it
   stays as it is, and is read for one thing: A HOME SCREEN THAT WAS NEVER
   ARRANGED starts with the apps the person had starred, in their starred
   order, then the rest (`starred.ts` `seeded`, worked out each time from
   the apps and the old value, with no write; the owner: "Home screen
   order can be seeded by any favorites the user may have"). Once the
   person arranges the home screen their layout is kept and rules.
   Alternative not taken: the list of every installed app always
   on screen, as a column at the left with a dot beside the loaded ones
   (what this was until 2026-12-10); with each app's own header under the
   dock's top strip it made two bars and a column around every page, and
   on a phone a strip of the dock's at the bottom where an app's own tabs
   belong.
4. **The dock is ONE BAR across the top, 44 pt high, on every screen.** Left:
   `Network ▾ / <the open app's icon and name>`. Right: the account's
   button (picture, name, fuel under the name), which opens the account's
   panel: who it is; the fuel section, which is one link to the Resources
   app; the balance of the system token and of no other; the accounts of
   this device to switch to; "Log in to another account" and, under a rule
   of its own, "＋ Create a new account"; Profile, Account & keys,
   Settings, Sign out. On a phone (up to 700 px wide): the network's icon at
   the left, the open app's icon and name CENTRED ON THE SCREEN, the
   account's picture at the right with the fuel under it; Apple's sizes
   (17 pt text, every control at least 44 x 44 pt, rows at least 44 pt);
   the device's safe areas are left clear (`viewport-fit=cover`,
   `env(safe-area-inset-*)`), and the app's frame is everything between
   the bar and the home indicator, so an app's own tab bar is the only bar
   at the bottom. One palette, the dark one, whatever the device prefers:
   the apps are dark by default. Alternative not taken: the dock on the
   left, and on a narrow screen a bar of the dock's along the bottom with
   the first three apps and "More" (what this was until 2026-12-10). Also
   not taken: an API by which an app puts its title or its sections into
   the bar; the bar would then say things the dock cannot vouch for, and
   every app would look different in the one place that is the network's.
5. **An app's frame is the size of the stage and scrolls inside itself**, as
   in a tab. Alternative: the frame as tall as its page with one scroll bar;
   it puts an app's dialogs off the screen.
6. **The approval page's address is made by the dock**: the owning app from
   the supervisor's word, the fixed path `/approve.html`, the request's id,
   the dock's account. Alternative: the route the plugin names; then a plugin
   chooses what is loaded over another app.
7. **One approval at a time.** The same request said again while its page is
   up (an app that made several calls at once, each held for the one decision)
   is that page's: nothing more is shown and nothing is refused. An approval
   page that never loads is said so in the panel ("<App> could not show its
   question here"), and the dock sends nobody anywhere for it.
   A second, different request while one is up is answered
   at once with the owning app's own refusal, as if the person had closed it.
   Alternative: a queue.
   **An app that asks again at once can be blocked.** When a request of app
   A's page is shown or refused as busy less than 2 seconds (a constant,
   `ASK_AGAIN_MS`) after A's previous one was put up or ended, the dock's
   own bar says "Block @A from making requests? You can re-enable it in
   Settings." with Block and "Not now". A is the app WHOSE PAGE ASKS, never
   the app whose page would answer. Blocked, A's requests are answered at
   once as undecided and nothing is shown; what A has up comes down. The
   block is one of the account's settings (`asks`, read through the one
   filter at every request, so "Allow again" in Settings holds from the next
   request with nothing loaded again), and it goes when A leaves the
   account's list. Dropping it signs nothing: it is dropped on this device
   at once and rides the next settings write the person causes. An app
   removed and added again on another device, between two reads of the
   list on this one, keeps its block here. The owning app still records each request of a blocked
   app until it runs out (the wallet takes eight waiting requests of one
   app for one account, then refuses more itself): the dock does not see
   a request before the owning app has made it.
8. **Closing the dock's window (its ×, or Escape) is not a decline.** It tells the supervisor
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

16. **The dock's account has two keepers, and the dock shows apps only while
    they agree** (2026-12-10). The NODE says whose session the dock's host
    has (a cookie: the name in the header). The SUPERVISOR'S FRAME says who
    the dock is entered as on this device (its own origin's storage: the
    account's records, token and key), and that is what every app's page in
    the dock acts through. A cookie has no port and outlives what a browser
    clears of a site's storage; the storage belongs to one scheme, host AND
    port. So the two can part: a person signed in at one port of a network
    and opened the same network at another (seen on the demo: 8080, then
    8180), or a browser dropped the supervisor's storage and kept the
    cookie. THE RULE: while the dock shows an account, an app's page in it
    either acts as that account or the dock offers the one press that makes
    it so; a page is never left to show a "Sign in" of its own. What is
    built (`carry.ts` top, `main.ts onDevice`, `desk.ts parted`):
    - the dock asks the supervisor's frame who it is entered as, on its own
      channel, as it starts, and hears it again in every state the frame
      sends;
    - a page is never told a state of anybody but the dock's account (not
      another account's, not nobody's);
    - when they differ every app's frame is discarded and the node is asked
      again (the usual case is a switch or a sign-out in another tab: the
      dock then starts again as whoever the node says). If the node still
      names the dock's account, the dock says "This browser cannot act as
      <you> here yet" over the stage, with "Sign in here as <you>" (the
      account module's own round as that account, back to the same address)
      and "Sign out", and loads no app until the frame says the dock's
      account.
    Alternative not taken: show the dock as signed out whenever the
    supervisor's frame holds nobody; the person would then not be told
    which account the network still has a session for, nor how to end it.
    NOT SEAMLESS: at the sign-in page the person types the account's name
    and confirms with its passkey. That page takes no account's name from an
    address ("an address is not the visitor's wish", Supervisor
    `sign-in/account.ts`), so the dock cannot fill it in.

17. **The bar's two figures are read from the apps that own them, on
    channels the dock opens as those apps' views** (2026-12-10; the owner
    confirmed it). The account's fuel and its balance of the system token
    are the account's own: a service answers them only to the account
    itself, and the dock's page holds no token and may ask no app's host as
    the user (`/proxy/<service>/` asks as nobody). So the dock asks the
    resource app's client plugin (`vserver`: `fuel()`) and the wallet's
    (`tokens`: `token(id)`, `balances(page)`) through the one supervisor,
    each on a channel of its own that it opens as that app's view
    (`carry.ts ask`, channels `dock/<app>`, which no page's channel can be
    named), and shows what they answer. WHY THIS IS RIGHT AND NOT A
    STOPGAP: both are bundled apps of the network, and any app may act as a
    view of another app where the query permission is granted, because it
    only reports what the source app says. The dock is admitted by the
    supervisor to name the app a channel is the view of (Supervisor
    `host/shell.ts`). A NON-BUNDLED app that wanted to show another app's
    figures this way would need that query permission granted by the user
    first. What the dock works out itself is one number: FUEL IN PERCENT is
    the fuel tank's balance over its capacity, both whole numbers of the
    billing token's smallest unit, rounded down (`desk.ts fuelPercent`).
    Fuel is one tank that CPU time, network use and disk writes are all
    charged to at their prices, so there is a real single figure and no
    "scarcest of several" is taken. THE SYSTEM TOKEN is the token the
    network bills in, as the resource service says (`fuel().token`); its
    amount is written by the wallet's plugin with the token's own decimals
    and shown with the token's own label; no name is written in the dock.
    On a network that does not bill there is no fuel line, no fuel section
    and (the system token then being unknown to the dock) no balance row.
    The figures are asked for when the dock starts as an account, each time
    the account's panel is opened, and when either plugin says something
    changed (`billed`, `balance_changed`); nothing polls. Alternative not
    taken: a new request of the supervisor's own ("the account's summary")
    answered by the host; it would put two apps' figures into the host's
    code. Also not taken: the landing page's `card()` convention; a card is
    lines of text for a person, and the bar needs a number.
18. **When the dock's account changes, every app's frame is loaded anew, at
    the same address.** Switching to another account of this device, or
    adding one, is the network's own round at the top, and it comes back to
    the address the dock was at (`/@forum/c/<community>`), not to `/`. The
    dock starts as the new account, discards every frame, and opens the app
    that was in front at that route; the app says itself what that place is
    for the new account (a community it may not read shows its closed
    door). Alternative not taken: telling the open app that the account
    changed and letting it repaint; an app that kept anything of the last
    account in memory would show it to the next.
19. **"Settings" in the account's panel is the dock's own settings**: how
    things look (decision 24), and forgetting where each app was. The
    first is one of the account's settings (`desk.ts HomeSettings`, kept
    through common-lib `settings.ts`); the second is an action on what the
    dock keeps on this device of where each app was, not a setting. (Which
    apps are favourites was a third until 2026-12-20: decision 3.)
    Alternative not taken: a link to an app of settings; there is none.
20. **The fuel link opens "Get resources" in the Resources app,
    `/@vserver/#get`** (`main.ts GET_RESOURCES`; 2026-12-10). That section
    is the first of the app's one page: the account's fuel, "Fill now" and
    auto-fill on or off, with the figures its plugin reports and no other
    (`packages/system/VirtualServer/ui/src/components/get.tsx`). A fragment
    and not a path: the app's host has no routes, and `/get` answers 404.
    The app's page focuses its button when it is the page that has the
    keyboard, and THE DOCK GIVES THE KEYBOARD TO THE APP IN FRONT
    (`main.ts keyboardTo`: the frame is focused when the app is shown and
    when its page says hello; the same makes the Terminal typeable on
    arrival). Alternative not taken: `allow="focus-without-user-activation"`
    on the dock's frames. That would let every app's page, in front or not,
    take the keyboard whenever it liked; here the dock decides, and only
    for the app the person is looking at. (Until 12-10 the Terminal's page
    asked for the focus itself and the browser logged a refusal each load.)

21. **The welcome of a new account is an itinerary the dock holds; each
    step is one app's own page; a page says "done" by asking for Home**
    (2026-12-10). After an account is made, three apps each have one
    question for it: Profile (a picture, a name, a few words), Contacts
    ("Add @inviter as a contact?"), Favor ("Extend good will"). Only the
    dock can go from one app to the next, so the dock keeps the list
    (`desk.ts welcomeSteps`): the app and the fixed path `/welcome.html`,
    with `?inviter=<account>`. It shows each in the stage like any app's
    page, under the bar, which says only which app it is. Each page asks
    its question AS THE ACCOUNT through its own plugin and draws no
    header; the dock draws none of it and learns no answer. Save, Add,
    Extend and every "Not now" end the step alike: the page asks the dock
    for Home (`dock.open("home")`, the message a plain link to Home in any
    app's page already sends). From the app the itinerary stands at, the
    dock takes that as "this step is done" and shows the next; after the
    last, its own landing page. From any other app it is what it says:
    Home. So NOTHING WAS ADDED to what a frame may say, and common-lib is
    unchanged.
    - *Kept with the account's desk, on the device* (`desk.welcome`: the
      inviter and the step). A reload comes back to the same step. (No
      step takes a round of its own any more: decision 2.)
    - *It is an offer.* It ends when its last step is done, and also when
      the person goes anywhere by themselves (an app from the bar, Home,
      Back). An app's welcome page is then taken away, so the app opens at
      its own first page afterwards.
    - *A welcome page is never in the dock's address.* The address during a
      step is the app's alone (`/@profiles/`), and the dock, having an
      itinerary that stands at that app, shows the step there. (When this
      was decided the node answered an address of the dock's that ends
      like a file, `/@profiles/welcome.html`, with "not found", which broke
      the way back from the sign-in round and every reload. It no longer
      does, for any app's place: "An address that loads", below. The rule
      stays for the itinerary's sake: the step is the itinerary's to show.)
    - *Where the inviter comes from:* THE INVITE'S RECORD ON THE CHAIN.
      The dock's address names the inviter AND THE INVITE,
      `home.<network>/?welcome=<inviter>&invite=<id>` (the id as the
      invite's link writes it; the invite's accept page,
      `invite.<network>/i/<id>`, sends the account it made there). An
      address can name anybody, so it is a claim: the dock reads the
      invite (`giftInvite(id)` of the invite service, through its own
      host; `ui/src/invited.ts`) and starts the itinerary only if that
      invite was USED, IT MADE THE DOCK'S ACCOUNT, and its inviter is THE
      ONE NAMED. Which account an invite made is told to its inviter
      alone (gofractally/psibase#2532): the record the dock is given
      names no account. Whether the invite made THIS account is answered
      to the account's own session with the invite service (and to its
      inviter); a request through the dock's host carries no session and
      is told no. So the dock asks the invite app's plugin through its one
      supervisor, as the account signed in (`made_me(id)`), and takes
      nothing but its `true` for a yes. The arrival address may also carry `next=<app>/<path>`
      (where the visitor was going when they chose to sign up; every byte
      but letters, digits and -._~/ percent-encoded). Anything else, an address that names an
      inviter and no invite, and a record that cannot be read: the plain
      landing page, and nothing is said of anybody. Each page is given
      both (`/welcome.html?inviter=…&invite=…`) and checks the same
      record for itself before it names the inviter (Profile's "From
      @inviter: … fuel · … gift · a … favor" is that record's figures;
      Contacts says "They invited you" only then; Favor's step is passed
      over where no favor of the inviter's is on record). `/?welcome`
      alone names nobody: only Profile's step is shown. (Until
      2026-12-10 the address named the inviter alone and was believed;
      that form now starts nothing.)
      Alternative not taken: keep `/?welcome=<inviter>` and have the
      pages speak of an "unverified" inviter. A sentence nobody can vouch
      for is not worth showing, and the pages would each need a second
      wording.
    - *Each page also works at its app's own address*
      (`profiles.<network>/welcome.html?inviter=…&invite=…`): done then
      goes to the app's own page.
    Alternatives not taken: a new message `done` from a page to the dock
    (cleaner to read, but it changes common-lib, which every app on a
    network shares, for something an existing message says); the dock
    drawing the three questions itself (the dock never asks about an app's
    action); each app sending the person on to the next (no app navigates
    to another, and no app should know the order).
22. **With no app in front the dock shows its own landing page**: "Welcome
    to <the network's name as the bar has it>", a search field over the
    apps, and every app this network has with its icon, its name, its one
    line and Open. The list is the dock's own (`apps.txt`, held to what is
    installed, decision 3), and the one line is that list's: an app whose
    entry has none shows none; nothing else is said of an app. The search
    looks at the name, the line and the account. This replaced the grid of
    tiles headed "Your apps". The approved drawing grouped the apps under
    "Start here" and "More apps"; the dock has nothing that says which apps
    those are, so there is one list, in the list's order.

23. **"Account & keys" opens in the dock's frame, and uses no passkey
    there** (2026-12-10; the owner: "account and keys app needs to be
    reworked to fit more naturally within the iframe layout"). It is the
    network's sign-in page at its manage step, at the supervisor's host: the
    one page of that host the dock frames, at the one address
    `/@supervisor/` (`desk.ts KEYS_APP`, `keysPage`), with no round: it
    lists this browser's accounts from the supervisor's own records and
    needs no session at any host. In the frame it draws no mark, network
    name or card of its own: the accounts down the left, the chosen account
    beside them, on a phone one column with its two sections on a 49 pt bar
    (`Supervisor/ui/sign-in.html`, `data-layout="dock"`).
    WHAT IS NOT DONE IN THE FRAME: anything with a passkey. The vault's
    frame answers the sign-in page about a passkey only while that page is
    the top of the tab, and that rule is kept. An owner-key action (sign out
    other devices, pause, freeze, change or approve the recovery partner)
    or "Export signing key" pressed in the frame is kept for the tab (the
    supervisor's own `sessionStorage`, good for two minutes under a
    one-time value) and the dock is asked to take the tab to the same page
    (`{type: "account", want: "go"}`: the dock goes only to
    `supervisor/sign-in.html`, `vault/passkey.html` or itself,
    `desk.ts keysMayGo`). There the page does exactly what it does without
    a dock (the passkey on the vault's own page, the owner key, one
    transaction) and returns to `/@supervisor/` with what it has to say,
    again kept for the tab and never in an address
    (`Supervisor/ui/src/sign-in/in-dock.ts`). "Choose an account" and
    "Recover an account" are the sign-in page's own steps in the tab; no
    step but `manage` shows anything in a frame.
    WHO MAY FRAME IT: the node says (`Supervisor/site-settings/_csp-paths`,
    `/sign-in.html`: `frame-ancestors 'self' home.<root>`); every other
    page of that policy and the switching page are as before.
    WHAT THIS GIVES UP: the dock's page can now draw over, or make a person
    press in, the list of accounts and its buttons. What a press there can
    do without a passkey is "Remove from this browser", "Sign out of this
    browser" and turning fast switching off for an app: all undone by
    signing in again, none moves a key or funds. Everything else still
    stops at the vault's own page, at the top, for the passkey.
    WHAT IS LOST IN THE FRAME: the line "Terminal: key handed over …" is
    read from the vault only by the page in a tab of its own (a passkey
    question, which the vault's frame does not answer in a frame); the
    frame shows the note of the last such visit.
    While this device's supervisor is not entered as the dock's account
    (decision 16) no page is framed and the entry opens the page in the
    tab, as before. Alternatives not taken: letting the vault's frame
    answer the sign-in page inside the dock (it cannot tell that page from
    the dock's own supervisor frame, which passes on apps' calls); an app
    of its own for keys (the accounts on this browser are the supervisor
    origin's records, which no other origin reads). Run:
    `demo/e2e/keys-walk.mjs`.

24. **How things look is the person's choice: Settings, Appearance, Dark /
    Auto / Light; every page of the network honours it** (2026-12-10, the
    owner: "The user's settings should let them pick dark/auto/light and any
    app should be able to query the user's preferences and be expected to
    honor it"). Auto is the device's scheme, live; it is the default and
    what holds signed out. The choice is per account. It is the first key
    of THE USER'S PREFERENCES (common-lib `preferences.ts`;
    Supervisor/DOCK-APPS.md section 10), which any page reads
    (`preferences.current`, `.scheme`, `.subscribe`), in the dock and at its
    own address. HOW IT REACHES A PAGE: the dock writes the account's
    preferences into a cookie of the network's domain (`keepPreferences`),
    which every page's first script reads before the page is drawn
    (`/common/preferences.js`), and says them to each page under the bar
    (its hello, and a `preferences` message when they change). The library
    then holds the page to the scheme: `color-scheme` and `data-scheme` on
    the root, the shared theme's root class, and, when the choice is Dark or
    Light, every `@media (prefers-color-scheme: …)` rule of the page's own
    sheets answered with the choice (given its own words back for Auto). So
    a page written for the device, with both palettes, needs no code. The
    dock's own page is written the same way (`dock.css`: the dark palette,
    and the light one under the media rule) and loads the same script. A
    frame is still not shown until its page has said hello. NO FRAME FIRST
    IN THE DEVICE'S SCHEME (2026-12-12): a sheet that is a file
    (`<link rel="stylesheet">`, which is what a build makes of `dock.css`)
    used to be answered when its link said `load`. A browser applies the
    sheet before it says so (at once, as the link is added, where it still
    holds the file in memory), and now and then drew one frame between the
    two: the bar and the stage in the device's palette under a root that
    already said the person's. That was the scheme walk's "the dock, loaded
    anew" (filmed; 47 of 150 loads of the dock straight after a choice in
    Settings, none in 790 loads after another page). The library now
    answers such a sheet in the task its link was added in when the sheet
    is in already, and otherwise in the callbacks of the frame that first
    uses it, which run before the frame's styles (`makeSheetWatch`);
    nothing runs per frame once every sheet has loaded, nor under Auto. WHERE IT IS
    KEPT: as the account's settings (`settings.ts`; DOCK-APPS.md section 11:
    a sealed file of the user's own in Files, with a copy on the device),
    read and written since 2026-12-11 (decision 35); the cookie is the
    device's carrier to the other pages, not the store. ALTERNATIVES NOT TAKEN: (a) one look, the dock's, dark for
    everything (this decision until the evening of 2026-12-10: it needed no
    light palettes, and made the person's device setting mean nothing);
    (b) the supervisor's storage as the carrier, asked through its frame:
    the answer comes after the page has drawn, so every page flashes, and a
    page at its own address would load a frame only to learn its colours;
    (c) a table on chain: follows the account, and costs a transaction and a
    service for a thing a file of the user's does. WHAT THE COOKIE COSTS:
    any page of the network can write it (so it holds nothing but looks),
    the node is sent it with every request, and it is this device's only.
    Not covered: `matchMedia` asked from script for colours (use
    `preferences`), `<picture>` sources, style sheets of another origin;
    the vault's own pages load nothing shared and follow the device. Run:
    `demo/e2e/scheme-walk.mjs`.

25. **The app in front may ask the dock to take the tab to a page of ITS OWN
    host** (`leave`; `desk.ts appMayLeave`; 2026-12-10). An invite's accept
    page is shown at the top and never in a frame, and the frame's sandbox
    lets it move no tab: "Create" (on this device) and "Use it on this
    device" in Invite did nothing in the dock until this (found by
    `demo/e2e/invite-more.mjs`). The dock goes for the app in front, to an
    address of that app's own origin, and nowhere else. Alternative not
    taken: `allow-top-navigation-by-user-activation` on the frames, which
    lets any framed page send the tab to any address on a press, and does
    not serve "Create", whose press is spent by the time the wallet has
    approved.

26. **After a switch of account everything reads as the account again,
    with no reload** (2026-12-10; the owner, after making an account by an
    invite and switching back: Resources said "permission denied:
    '<account>' must authorize your app to make this query" and the bar
    showed no fuel). THE CAUSE: an account switched away from gives up its
    sign-in for the dock (`host:auth`), and the node answers a request that
    carries a token given up AS NOBODY, not with a refusal. The supervisor's
    host for that account (a SharedWorker, one per user) lives on while any
    frame of that user does: the dock's tab stays through a switch made in
    the supervisor's window, and a second tab of the dock keeps it too. On
    the way back the key store has a new sign-in and the host the old one,
    and nothing told it. THE FIX (Supervisor `host/remote.ts`, "A TOKEN
    GIVEN UP ELSEWHERE"; `host/worker.ts`): when a frame joins a host that
    already holds a token, or a page is attached to one, the host asks the
    node whose the token is (`/common/whoami` with the token alone, at most
    once in five seconds); if it is no longer the user's, the frames are
    asked for the token from the key store, and what pages call meanwhile
    waits for it. And the dock asks again for a figure it could not read
    (`main.ts readFigures`: a few times, a little later each) and says why
    on the console (`dock: the fuel of … was not read: …`). Alternatives not
    taken: the node refusing a token given up with 401 (the host then
    renews by itself; a change of the node's answer to every caller, and
    the anonymous answer is deliberate for a page of another app);
    ending the account's host at the switch (the sign-in pages do not know
    the workers, and another tab may be using it). Runs:
    `demo/e2e/switch-walk.mjs` (a second account added, back, a reload,
    again, and three switches in place with every app read each time),
    `demo/e2e/invite-more.mjs` (`VIA=link`: the invite's link in another
    tab while the dock's tab stays), `demo/e2e/shell-walk.mjs` step 11.

27. **The dock is what a person installs: one app per network, and it is
    Home** (2026-12-10; the owner: "we want to encourage the app to be
    installed as a PWA and to perform well in that capacity"). An installed
    web app is one origin and a scope inside it. Every app of a network is
    an origin of its own, and Home frames them all under its bar, so the
    manifest is Home's (`/manifest.webmanifest`: `id`, `start_url` and
    `scope` all `/`, `display: standalone`) and nothing else of the network
    has one. Its icons are the dock's own mark (the house of the page's
    `<link rel="icon">`), drawn at the sizes a launcher wants, one pair with
    the ground to every edge for a launcher that cuts its own shape
    (`maskable`), one for an iPhone. No shortcuts: the only places the dock
    has on every network are its own page, which is where it starts, and
    "Account & keys". No badge on the installed icon: the number by the
    bell (decision 47) is not put there. Alternatives not taken: a manifest for each app
    (a person would install a dozen icons, each signed in apart, and none
    could show another's approval); `scope_extensions`, by which Chromium
    lets an app name other origins as its own (experimental, and every
    app's host would have to carry a file that vouches for Home).
28. **The manifest carries the network's own name, written in by the
    dock's worker.** The file as built says "Home": a build does not know
    which network it will be installed on. The dock tells its worker the
    name the bar has (the supervisor's `network-name`, else the host) and
    the scheme in use; the worker answers `/manifest.webmanifest` with the
    file's own content and those two things changed (`sw-core.ts
    personalise`), and the page has the browser read it again. So the icon
    on a person's screen says "Fractally", in the bar's colour of their
    scheme, and the address, type and content of the manifest stay a real
    file's. An iPhone is also told by `apple-mobile-web-app-title`, which
    the page keeps to the same name. Before the worker controls the page
    (the very first visit) and where a browser reads a manifest past the
    worker, the name is "Home". Alternatives not taken: a manifest made in
    the page (`blob:`), which needs the page's policy opened for it and is
    not a file an installed app can ask for again; a service that answers
    the manifest (Branding knows the name; it is another team's service,
    and Home has none of its own).
29. **The dock's worker keeps the dock's shell and nothing else**
    (`sw.ts`; `sw-core.ts routeOf` is the whole rule, and its test). KEPT,
    each by the hash of its content, in a cache named for the build: the
    page, its script and style, the opener frame, the manifest, the icons.
    Every address of the dock (`/`, `/@<app>/…`) is answered with the kept
    page. ASKED OF THE NETWORK FIRST, with the last answer used only when
    there is no network: the network's shared scripts (`/common/*.js`),
    exactly as without a worker. NEVER TOUCHED, never kept: who is signed
    in (`/common/whoami`), the script of a person's preferences
    (`/common/preferences.js`: it answers by the cookie; with no network
    the page goes without it and takes the device's scheme) and anything
    named for preferences or settings, a query, a transaction, anything under
    `/proxy/`, anything that is not a GET, anything of another origin. So
    nothing in a cache is an account's, and SIGNING OUT HAS NOTHING TO
    CLEAR THERE (walked with the worker in control: sign out, a second
    account, a switch back, a load after each; `pwa-walk.mjs` step 7b); what the dock keeps per account is what it kept before
    (its desk, in its own storage), and the address the installed app was
    put away at is forgotten at sign-out. A worker controls only its own
    origin: an app's frame, the supervisor's frame and shared worker and
    the vault's frame never pass through it, the dock still asks for each
    frame's document itself (so the identity gate's rule for a frame of
    the dock, decision 2 part 4, sees what it saw), and no round is added
    anywhere. Home's site is public on a gated network, so the kept shell
    is nothing a visitor could not load. Alternative not taken: keeping
    answers (the list of apps, the fuel) to show something while offline;
    they are an account's, they go stale, and offline the dock can do
    nothing with them.
30. **A new build takes over at once when nobody is in the way, and
    otherwise waits for the person; the shell is never more than one
    launch behind** (`pwa.ts`, "a new build"; `pwa-core.ts takesOverNow`).
    The browser asks the node for `/sw.js` past every cache each time the
    dock is opened (and the dock asks when it comes back into view after a
    quarter of an hour). A changed build is fetched whole into its own
    cache while the open page goes on with the build it started with. Then:
    found within five seconds of the launch, with nothing pressed and no
    question open, and not at an address that carries something to be read
    once (`?welcome=…`): the page is loaded again on the new build, once.
    Found later: "Update <network>" is the first row of the network's
    panel, and the page is the new build's on that press, or at the next
    load of the dock. THE DEPENDABLE PART does not rest on the browser's
    timing: a browser lets a waiting worker take over only when the one in
    place has nothing in hand, and Chromium was measured leaving it waiting
    for minutes after being told (about one load in three on the demo's
    gate chain). So the worker in place hands a NEW LOAD the page, script
    and style of the build that was fetched last (`sw.ts newer`, the name
    kept under `LATEST_KEY`), and tells that page it is ahead, so it is not
    loaded again when the new worker does take over. And a worker told to
    take over is waited for four seconds: after that the page offers
    "Update" instead of being loaded again under somebody later. So "at
    once on a young launch" is the usual case, not a promise; the promise
    is the next load. What is never stale: the network's
    shared library (the page loads it from the node every time), every
    app's page, the supervisor. So the only thing a launch can have that
    is older than the chain is the dock's own script, for that one launch.
    Alternatives not taken: the page from the network first, as before
    (every launch then waits on the node before the bar is drawn, and
    there is no shell without a network); taking over under the person at
    any time (every app's frame is loaded anew, and what was typed in one
    is lost); a banner (the bar has a place for it already).
    TAKING THE WORKER AWAY: a build made with `HOME_WORKER=off` registers
    no worker and ships `sw-kill.js` as `/sw.js`. A browser that has the
    worker fetches that file at the next opening of the dock. As soon as
    it is fetched (not when the browser lets it take over) it deletes every
    cache of the dock's; the worker in place makes no cache again
    (`sw.ts kept`) and so asks the network for everything; the page it then
    hands out is the build with no worker, which removes the registration
    itself (`pwa.ts`). When the browser does let it take over, it
    unregisters and loads the open pages again. So: gone within two loads
    of the dock at most, nothing pressed. `sw-kill.js` is plain
    script: it can be put in place by hand if the build is what broke.
    (Unregistering inside `install` was tried: it never finishes.)
    Walked: `demo/e2e/pwa-walk.mjs` step 8.
31. **With no network the shell opens and says so.** The worker answers
    the dock's address from what it kept; the node cannot say who is signed
    in, so the dock starts nobody, and `pwa.ts` covers the stage with "You
    are offline", the network's host, and "Try again" (it also tries by
    itself, and starts the dock when the node answers). A connection lost
    while the dock is open is one line under the bar; the open pages stay.
    Alternative not taken: showing the last account's desk offline; every
    app in it would be a browser's error page in a frame.
32. **How to install is SHOWN, for the browser and device a person is on,
    by one component, wherever installing is offered** (`ui/src/how.ts`;
    2026-12-12, the owner: "The installed web app needs to have some
    example screen shots, animated, showing how it is done on the
    browser/device they happen to be on"). It stands in three places and
    is the same in each: the sheet "Improve your experience" (decision
    38), a row "Install <network>" in the account's Settings that opens it
    in place, and the installed card of the page of ways. WHAT IT SHOWS is
    three drawn scenes, one at a time, with the step that goes with the
    scene marked in a numbered list under them. The scenes are drawn from
    elements (no captures: nothing to fetch, both schemes, and no picture
    of a browser that has since changed its looks). WHICH EXAMPLE is
    `pwa-core.ts` `wayOf`, and it reads THE BROWSER'S OWN WORDS FIRST:
    that this is the installed app (its display mode, an iPhone's
    `navigator.standalone`), and that the browser offered its own install
    question (`beforeinstallprompt`, held back by `how.ts`, the only
    listener for it). The user agent is read only to choose which
    hand-done example is drawn, and never makes a browser one that can
    install:
    - an iPhone or iPad (`ios`): Share, "Add to Home Screen", then open it
      and sign in once with the same passkey (its installed app has
      storage of its own). No button: there is no question to ask.
    - Safari on a Mac, 17 and later (`mac-safari`): File, "Add to Dock",
      sign in once.
    - a browser that offered its question, on a computer (`prompt`) or on
      Android (`android`, drawn as a phone): the steps, and ONE BUTTON,
      "Install <network>", that asks the browser's question. Chrome is
      named only when the user agent says Chrome and no other maker's
      browser.
    - Firefox on a computer (`cannot`): NOTHING IS CLAIMED OF FIREFOX. A
      recent Firefox on Windows may install a site as an app, and none
      could be looked at here; so the words hold either way: this page
      cannot start an install in Firefox, what to look for if that
      Firefox has it (described, not named: no entry was seen), and only
      then that Safari, Chrome and Edge can. Safari on a Mac before 17 is
      told it cannot, with its version. No picture, no button.
    - A CHROMIUM BROWSER THAT HAS NOT OFFERED, and Firefox on Android
      (`menu`; revised 2026-12-12, the owner: "This browser has not
      offered to install it" said nothing a person could act on): THE
      BROWSER'S OWN MENU PATH, drawn (the menu button ringed, the menu
      open with its entry ringed), with the labels of that browser and
      version (`pwa-core.ts` `browserOf` tells Chrome, Edge, Brave, Opera
      and Samsung Internet apart by `navigator.userAgentData.brands`,
      `navigator.brave` and the user agent; `chromeLabels` keys Chrome's
      by version). And under it, for a Chromium browser, WHY IT HAS NOT
      OFFERED, worked out by the page (`install.ts` finds, `install-core.ts`
      `diagnose` concludes; nothing is guessed): the address is secure;
      the manifest is linked, comes, is JSON, and has a name, a start
      address, a display that opens a window, and icons of 192 and 512 px
      that load; a worker is registered, controls the page and answered
      the manifest's request (the browser's own timing of it); and whether
      it is installed already (`navigator.getInstalledRelatedApps()`, for
      which the manifest names itself as a related "webapp"). THREE
      VERDICTS: installed ("It is already installed on this device: open
      it from …", said BEFORE the steps); ours ("This is our fault, not
      yours", with what failed and that it is for the provider, named with
      its host, to put right; also before the steps); clear (all in
      order, under the steps: the causes a page cannot see are NAMED AS
      POSSIBLE, never claimed: an offer closed before, a private window,
      a browser that has not decided yet; then what to do). Each check
      has a mark that is not only a colour, and a name for a reader.
    - a browser this page does not know (`unoffered`): said so, and to
      look in its menu. Nothing is claimed.
    - the installed app (`installed`): "Installed".
    WHICH LABELS WERE READ AND WHICH WERE NOT. READ in the browser's own
    English strings for macOS (`locale.pak`): Chrome 131 ("Cast, Save, and
    Share", "Save and Share", "Install <name>…", "Install Page as App…"),
    Chrome 158 and Chrome for Testing 159 ("Cast, save, and share", "Save
    and Share", "Install <name>…", "Install page as app…", the question
    "Install app?" with "Install", the address bar's "Open in <name>").
    NOT VERIFIED, written from memory: Chrome before 131, the version at
    which the case changed between 131 and 158, and Chrome's strings on
    Windows and Linux (the Mac's are shown); Edge ("Settings and more",
    "Apps", "Install <name>" / "Install this site as an app"); Chrome on
    Android ("Add to Home screen", then "Install"; "Install app" in older
    ones); Samsung Internet (the menu at the bottom, "Add to", "Home
    screen"); Firefox on Android ("Add app to Home screen" / "Install");
    Brave, Opera and other Chromium browsers (no exact place is promised:
    "look for … under Save and share"); Safari's "Add to Dock" and "Add to
    Home Screen" as before. Nor was it seen that `getInstalledRelatedApps`
    answers for an installed dock (a headless browser installs nothing:
    the walk makes the answer), nor that Chrome holds an offer back after
    one was closed for the time it is said to.
    THE STEPS ARE WRITTEN ONCE, in `pwa-core.ts` `exampleOf`; the test
    beside it reads every other source file of the page and fails if one
    of them says a step. FOR A PERSON WHO PREFERS REDUCED MOTION nothing
    cycles and no ring pulses: the three scenes stand under one another,
    numbered as the steps are. FOR A READER the stage is one picture whose
    text is the steps, and the list follows; the step that is on is also
    heavier and `aria-current`, so nothing is said by colour alone. In the
    installed app Settings has "Reload" instead of the row, since there is
    no browser button and nothing is pulled to refresh (a pull at the top
    of an app would load the dock and every open app again:
    `overscroll-behavior: none`). Alternatives not taken: captures of real
    browsers (they date, they are one scheme, and they would be fetched);
    a video; the steps as words alone, which is what was here, written out
    again in each place that offered to install; choosing the example by
    the user agent alone (a Chromium that has not offered would be told to
    press a button that does nothing).
33. **The installed app starts where it was put away, and Back is the
    dock's.** The dock's address is the open app and its place, so the
    address at the moment the app goes out of view is kept (device, not
    account; forgotten at sign-out), and a LAUNCH at the start address
    (the installed app, the first load of its session, no query) goes
    there before the dock reads its address (`pwa-core.ts resumeAt`). The
    dock's own page is not kept: left there, it starts there. Back and
    Forward move between the dock's places as in a tab (the history was
    always the dock's); with a panel of the bar's open, Android's Back
    closes the panel (`CloseWatcher`; nothing is added to the history the
    frames share). A link an app opens "in its own tab" leaves the
    installed app for the browser, as any address outside the scope does.
    The colour around the window (`theme-color`) is the bar's in the
    scheme in use, from the shared library's preference
    (`preferences.scheme`, decision 24), and an iPhone's status bar is the
    system's own (`default`): with `black-translucent` its text is always
    white, unreadable over the light bar.
34. **One place asks the browser to keep what is stored:
    `pwa.ts keepStorage()`**, for Home's origin, after somebody signs in
    and after an install. Chromium and Safari answer by themselves;
    Firefox asks the person, so there it is only called from a row in
    Settings. No other code of the dock or the library calls
    `navigator.storage.persist()`. IT COVERS HOME'S ORIGIN ONLY: the
    account's records, token and key are the supervisor's and the vault's
    origins' storage, which a browser counts apart. In Chromium nothing is
    cleared by time, only under pressure; in Safari a site's script-made
    storage goes after seven days without a visit unless the site is on
    the Home Screen, where the installed app has storage of its own that
    is kept. That is why the installed iPhone app is the durable one.
35. **The account's settings are a sealed file in the account's own Files,
    and follow the account to every device** (2026-12-11; the owner's rule,
    DOCK-APPS.md section 11). `@<user>/apps/home/preferences`: the
    appearance and the rest of `HomeSettings`, as one pjson document, sealed by the
    vault with the dock's own key for that account (`carry.ts seal`, on the
    dock's own channel: the supervisor takes the app from the dock's
    origin) and read and written through THE DOCK'S CLIENT PLUGIN
    (`client-plugin/`: `settings_read`, `settings_write`), which asks the
    Files app's plugin as one app asks another. The device's copy
    (`localStorage`) is the first picture; the file is read when the
    supervisor's frame says it runs as the dock's account, and again when
    the person comes back to the page (not more than every 30 s once
    read). A change is written once, 1.5 s after the last of a burst, from
    the account's fuel, with no question. NOTHING HERE EVER STOPS OR ASKS:
    a locked vault, no fuel, no folder: the device's copy stands, Settings
    says "Kept on this device, for @you only" instead of "Kept in your
    files, sealed with your passkey", and the next load tries again.
    WHY A CLIENT PLUGIN (the dock had none): the design book has an app
    reach its folder "through the files client plugin, as one app asks
    another", and Files knows WHICH app asks by the broker's stamp on a
    plugin's call. ALTERNATIVES NOT TAKEN: (a) the page calling Files'
    plugin through the host with the supervisor stamping the app: a second
    way to say who calls, in the broker, for one caller; (b) the dock
    asking as Files' own view (it may open a channel as any app's view):
    that is the user's own hand in Files, which no grant or quota holds.
    THE DOCK'S FOLDER IS GIVEN BY THE NETWORK, 64 KiB, without a question
    (Files `AppDefault`, set when Files is installed), because a question
    about 200 bytes of settings before the first page is drawn is worse
    than the risk; it shows under Apps in Files and can be ended there,
    and the dock then keeps the device's copy and does not ask for it
    back. THAT DEFAULT IS A PROPOSAL, not yet the owner's decision.
    The same carrier serves every app in the dock: a page's `seal` /
    `unseal` go to the one supervisor on that page's channel (the dock's
    hello says `carries: ["seal"]`).

36. **Which apps are in a dock is the app store's answer, and the landing
    page is the store's front** (2026-12-11; the owner: "the app store is
    what puts an app in a dock"). `ui/src/store.ts` (the rules, tested
    apart) and the "store" part of `main.ts`. THE DOCK'S LIST is
    `appstore`'s `my_apps` for the account: the apps the network pre-adds
    plus the ones the account added, in the account's order, each with the
    name and picture of its listing. It is asked on the store's own
    channel (`carry.ask("appstore", "my_apps")`, decision 17: the dock
    opens a channel as that app's view), so "signed in to Home" is enough
    and no app is opened to learn it. The last answer is kept on the
    device per account (`home.dock.v1`) and is the first picture of the
    next load; the store's answer replaces it.
    THE LANDING PAGE under the account's own apps is discovery: the
    store's categories, its featured apps and its list, each row with
    "Add" (one call, `add`, on the same channel; the dock redraws on the
    store's `changed`) or "Open". A row's name opens the store's page of
    that app in the frame. "Get more apps" in the network's panel opens
    the store. PICTURES are the
    store's own door for a listing's picture, asked through the dock
    (`/proxy/appstore/listing/<app>/icon`): the dock's session serves it,
    so a gated network needs no exception. A picture that fails is the
    app's letter. AN APP THAT IS PRE-ADDED BUT NOT LISTED (today: the apps
    whose site is still in Sites) is in the dock by its account, named
    from the network's `apps.txt`. WITH THE STORE ON A NETWORK THE STORE
    ALONE DECIDES: `apps.txt` only names things, it puts nothing in a
    dock. THE DOCK ASSUMES THE STORE: a network without the AppStore
    package has an empty dock and a line saying the store is waited for.
    AN ADDRESS THAT NAMES A LISTED APP OPENS IT whether or not the account
    added it (the store is asked about that one account, once); it is in
    no list until it is added. An account the store does not list gets
    the line and the link to a tab of its own, as before. The search
    field looks in both parts and says `No app matches "..."` once, when
    neither has it.
    The worker (decision 29) keeps none of this: `/proxy/...` and the
    store's queries are never cached.
    ALTERNATIVES NOT TAKEN: (a) the dock reading the store's query
    service itself through `/proxy`: answered as nobody, so it cannot say
    whose apps; (b) (was about the panel's "All apps", which is gone:
    decision 3); (c) an
    exception in the gate for the store's pictures: the dock's own session
    already serves them.

37. **An app's link to another app of the dock is shown IN THE DOCK,
    whatever window the link asked for** (2026-12-11; the owner, in the
    installed app: "App Store / Forum [Open] opened it in my browser at
    forum.psibase, when it should have kept me in the PWA"). The store's
    "Open" was a link with `target="_blank"`. The library hands such a link
    to the dock as "a tab of its own, please" (`open-link`), and the dock
    opened one: in a browser a second tab at the app's own host, outside
    the dock; in an installed app, whose scope is the dock's host, the
    system's browser. Two changes, one behaviour in a tab and installed:
    - *The store's Open is a plain link* (`AppStore/ui`, `app-view.tsx`):
      the library says `open-app` and the dock shows the app in its frame.
    - *The dock decides by the address, not by the window asked for*
      (`main.ts`, "open-link"; `desk.ts appAt`): a link that names another
      app the dock shows (in the account's dock, or listed by the store)
      is shown in the frame at that place, `target="_blank"` or not. Only
      an address the dock cannot show (another site, an account that is no
      app, the same app's own second tab) still gets a tab: leaving is the
      point there, and an installed app hands that to the browser.
    - *An app that is listed but not added opens all the same* (`openFor`:
      `dock.open`, a plain link): "try before adding", as an address
      already did (decision 36). It is in no list until it is added. An
      app the dock has not heard of is asked of the store once; what the
      store does not list gets its own tab while the press is fresh, and
      the dock's line with a link where the press was spent asking.
    WHAT STILL LEAVES THE DOCK'S HOST, on purpose: the sign-in round and
    the passkey (the supervisor's and the vault's pages, at the top:
    "The rules it keeps"); an invite's accept page (`leave`, decision 25:
    "Create" and "Use it on this device" in Invite; the page comes back to
    the dock by itself when the account is made); "Open <app> in its own
    tab" on the dock's two notes (an app that cannot be framed, an account
    that is no app); a window of another network (decision 10). Installed,
    the first two stay inside the app's window under the system's thin bar
    (the tab itself goes there); the last two are windows, so the browser
    takes them. NOT RUN ON A DEVICE: `demo/README.md`, "By hand".
    Alternatives not taken: (a) fixing the store's link alone: every other
    `target="_blank"` link to an app of the network (a post in Forum, a
    token's terms at its issuer, a site's banner in Files) would still
    hand an installed person to the browser; (b) a branch for "installed"
    (`display-mode: standalone`): two behaviours to keep right, and a
    second tab outside the dock is no better in a browser; (c) letting
    frames open windows (`allow-popups`): the escape itself.
38. **In a tab of a browser the dock makes ONE quiet offer, "Improve your
    experience", which opens a sheet of two cards; nothing is asked on the
    landing page and nothing is kept about it** (2026-12-12, replacing the
    invitation card and the level's block; the owner: the block in the
    network's panel "is overly obtrusive and misses the primary point of
    the installed app.. on desktop, there is probably an elegant way to
    advertize the install options in the top center of the menu, a mild
    triangle alert, improve your experience. Then he click on it and get
    some nice cards giving the options.. In mobile, it should be the top
    menu item, before favorites, but need not be so intrusive"). WHERE
    (`pwa-core.ts` `improveAt`): only at the level `web` (decision 39) and
    only for somebody signed in.
    - A WIDE WINDOW (over 700 px): one item at the top centre of the bar
      (`#up`), a small triangle drawn in lines and the words, in the bar's
      muted colour with no ground of its own. IT IS WITHIN THE BAR'S RULE:
      the level is how this device reaches the network, which the dock
      knows by itself; no app says it or can put anything there. It never
      touches what the bar holds (`pwa-core.ts` `fitBar`, fitted again
      whenever a part of the bar changes size): at the centre with its
      words when that is clear of the network, the open app and the
      account by 12 px; else the glyph alone at the centre, under the same
      name for a reader and as a tip; else the glyph as near the centre as
      the room allows; with no room for the glyph, nothing.
    - A NARROW ONE: the first row of the network's panel, above
      everything else in it: the triangle, the words, a chevron. A row like any other
      (44 pt), no heading and no buttons in it.
    THE SHEET is the dock's own (`#improve`, a `<dialog>` shown as a
    modal: the browser keeps the keyboard in it and closes it on Escape
    and on Android's Back; "Done" and a press beside it close it too, and
    the keyboard goes back to what opened it). It drops from under the
    bar, as everything the bar opens does, in the dock's palette of the
    scheme in use, clear of the safe areas; on a narrow window it is the
    whole width under the bar. It says where the person is ("You are here:
    Web, a browser tab. It works, but what the browser keeps for you may
    be cleared, and you take the word of the provider (<the network's
    host>) for everything."), the network's name and logo (decision 42),
    and then two cards, AS HIGH AS EACH OTHER where they are side by side
    with their presses on one line at the foot, stacked on a narrow
    window:
    - **"Install to Home Screen"** on a phone or tablet, "Install to your
      Dock" in a Mac's Safari, "Install as an app" in a browser on a
      computer (decision 39: one source), with "progressive web app" as a
      small quiet note beside the title; marked "Next step". WHAT IT
      GIVES, THE FIRST REASON FIRST (decision 43): a titled lead, "Keeps
      what is yours.", said as this browser does it; then "Remembers your
      settings from one visit to the next."; then, IN THE OWNER'S WORDS,
      "Opens with no network (some apps inside still need it today)."
      (THE FACT, decision 31: today no app works with no network; the
      shell opens and says so. The line claims no more than his words);
      then two lesser points, each by itself and quieter: "A window of its
      own: apps stay inside it." and "Starts faster.". WHAT ONLY THE
      WORKER GIVES (the offline line, the faster start) IS SAID ONLY WHERE
      THE WORKER HOLDS THE SHELL (`how.ts` `shellKept`: this build has a
      worker and it controls the page): not in a `HOME_WORKER=off` build,
      nor before the worker has taken the page. Then how it is installed
      here, shown (decision 32), with the browser's own question on a
      button where the browser offered one.
    - **Desktop app**: one program on a computer in one of three modes,
      Light, Full State and Full Validator, each in two or three sentences
      (`ways-core.ts` `MODES`), FULL STATE MARKED "Not built into the app
      yet." (the program has `light` and `full` today, and its `full` runs
      every block itself, which is the Full Validator). On a computer (a
      wide window that is no phone's or tablet's): THE DOWNLOAD for this
      platform where the network has published one (decision 41), and
      "How to build it", which opens the page of ways at that part. On a
      phone there is no press: "On a computer. Open <network> there to
      download it. On a phone, installing to the Home Screen is the way."
      (the owner: "PWA is only option for mobile. On mobile we should
      [show] the desktop options, from an education perspective").
    THE SHEET YIELDS TO THE DOCK'S OWN QUESTIONS (`pwa-core.ts`
    `sheetStays`): it is modal, so an approval page raised under it could
    not be pressed. It closes when the dock raises one (`#ask`), is not
    opened while one is up (the bar's item goes for that time), and closes
    when the account signs out under it.
    "THE PROVIDER" IS SAID WITH WHO IT IS, everywhere: "the provider
    (psinet.example)", the network's root host as the dock knows it
    (`ways-core.ts`: every line writes the mark `{provider}` and is shown
    through `say`; a test fails if any exported line says the word
    without the mark, or if a page's source writes it).
    NOTHING IS KEPT: there is nothing to dismiss, so no "Not now", no 14
    days and no record on the device (the key `home.pwa.v1` is no longer
    read or written; nothing is migrated). The offer goes by itself when
    the person is no longer on the web. A NEW ACCOUNT learns of installing
    from the same item: it is in the bar from the first page after the
    welcome (the row, on a phone, the first time the apps are opened), so
    the landing page a welcome ends at shows no card either. Alternatives
    not taken: THE INVITATION CARD that was here (a card of the landing
    page with reasons, one button and "Not now" for 14 days): it stood
    between a person and their apps, asked to be answered, and its reasons
    began with the window rather than with what is remembered and kept;
    THE LEVEL'S BLOCK that was the first thing of the network's panel ("You
    are using <network> in a browser tab", "Install the app", "Other
    ways"): three lines and two buttons over the apps in a menu a
    person opens all day; a dot on the network's button: it says nothing
    of what it is for; the item at every level (in the installed app it
    would offer a program with no download); a sheet from the bottom (what
    the bar opens drops from under it, on a phone too); keeping one card
    at the end of the welcome "that opens the same sheet": the item is
    already on that page.
39. **The level: Web, installed (called by where the device puts it), and
    the desktop app's modes.** WHAT INSTALLING IS CALLED has one source,
    `pwa-core.ts` (`placeOf`, `INSTALL_TITLES`, `INSTALLED_NAMES`,
    `PWA_NOTE`; the owner, 2026-12-12: "Install to Home Screen" with a
    small "progressive web app" annotation, not "(PWA)"): on an iPhone,
    iPad or Android, "Install to Home Screen" and the level "Installed to
    Home Screen"; in Safari on a Mac, "Install to your Dock" / "Installed
    to your Dock"; in any other browser on a computer, "Install as an app"
    / "Installed as an app". The sheet's card, the page of ways' card and
    column, the row in Settings and the level's name all take it from
    there; a test reads every other source file of the page and fails if
    one writes a title, the note, or "PWA" for a person to read. How a
    device reaches the network is a ladder: a tab of a browser, the
    installed app, the desktop app (psibrowser) in a mode ("Ways to use
    the network", below, says what each gives). THE DESKTOP APP IS ONE
    PROGRAM WITH THREE MODES, Light, Full State and Full Validator (the
    owner: "some of those are just settings of the light node, full
    node, etc... so one app 3 modes desktop only"): the mode is a setting
    of the program, not another thing to install. AS BUILT the program
    has two, chosen when it is started (`--mode light`, `--mode full`),
    and its `full` runs every block itself: that is the Full Validator.
    FULL STATE (the network's whole state kept by following its changes,
    without running the transactions) IS NOT BUILT: it is named wherever
    the modes are, marked "Not built into the app yet." each time, has no
    way to start it and no column in the table, and nothing is said of it
    in the present tense (`ways-core.test.ts`). The dock knows which rung
    it is on (`pwa-core.ts` `levelOf`; four values, `web`, `installed`,
    `light`, `full`, since no device can be at a mode that is not built):
    the program's own word in its web view's user agent
    (`psibrowser/<version> (light)` or `(full)`), else the mark its light
    mode puts on every reply (`Psibase-Light`, asked once of `/sw.js`),
    else the browser's display mode, else a tab. THE NAMES, wherever a
    level is said (`levelName`): "Web", the installed name above,
    "Desktop app, Light", "Desktop app, Full Validator". WHAT THE DOCK DOES WITH IT:
    at `web`, the one offer of decision 38; at every other level, nothing
    (the page of ways still marks "You are here" and the next step up).
    Alternatives not taken: saying the level in the network's panel at
    every level (a check mark and a line there for something that does not
    change); five levels, with Full State as a rung (no device can stand
    on it); calling today's `full` "Full" and leaving the three names for
    later (the page would then name a mode the owner's list does not
    have); two desktop cards, or one per mode (three installs would be
    implied where there is one program). KNOWN GAP: a psibrowser that does
    not yet put its name in the user agent reads as the light app when its
    replies are marked, and in full mode as a tab of a browser (which is
    then offered the installed app).
40. **The dock tells each page whether it is shown to the person; a frame
    in the back is kept, and told.** WHAT THE DOCK DOES WITH FRAMES: one
    frame per app the account opened since the dock's page loaded, made
    when the app is first brought to the front (`main.ts` `frameFor`) and
    KEPT, with no limit on how many; only the one in front is drawn (the
    others are `display: none`, `dock.css`). A frame is thrown away when
    the dock's account changes (all of them: decision 18), when a welcome
    page is left behind, and with the dock's page itself; after a reload
    only the app in front is loaded again, the others when they are next
    opened, each at its last route (`desk.ts`, `routes`). WHAT WAS WRONG:
    a browser tells a page whether its TAB is visible, so in a frame that
    is not drawn `document.visibilityState` stays "visible" and timers run
    at full rate. A page that paused by the document's word went on behind
    another app (the services team found Mining hashing at full effort
    there); any page with a timer, a poll or a clock had the same blind
    spot, and no page can find out by itself. THE DOCK KNOWS, SO IT SAYS:
    `shown` in its hello to a page (a page loaded in the back starts
    knowing it) and a `shown` message whenever that changes, to every
    frame it holds, an approval page included (`desk.ts` `isShown`,
    `makeFront`; `main.ts` `tellShown`, run by every draw and by the top
    document's `visibilitychange`). ONE NOTION FOR A PAGE, "shown to the
    person or not": shown is the app in front (for an approval page: the
    app it is on top of) AND the dock's own tab visible; so hiding the
    tab, or putting the installed app away, tells the app in front the
    same thing as bringing another app forward. A page asks common-lib,
    never the document: `dock.visible()`, `dock.onVisibility(handler)`,
    `dock.every(ms, work)` (DOCK-APPS.md, section 13); at its own address
    the same calls answer by the document, which is the same question
    where there is no dock. THE RULE FOR AN APP: no periodic work while it
    is not shown, and one read when it is shown again. The dock enforces
    nothing: a frame's timers cannot be stopped from outside it.
    ALTERNATIVE NOT TAKEN: tearing a frame down after it has been in the
    back for a while (or keeping only the last few), and loading the app
    again at its last route when it is next opened. That would bound
    memory and stop every timer whatever the app does, and it is cheap to
    build (the routes are kept already). It is not done because it loses
    what the page holds and the route does not say: a reply half written,
    a form, where a list was scrolled to, an approval the app is waiting
    on, a window of another network it asked for; an app would have to be
    written to survive losing its page at any moment, which none is, and
    a person who looks at the wallet and comes back would find their post
    gone. Nor is memory known to be a problem: nothing was measured that
    says so. TO REVISIT if a measurement says the kept frames cost a
    phone too much: tear down the least recently shown beyond a small
    number, and only pages that told the dock they hold nothing (a word
    an app would say; there is none today).
41. **The desktop app is offered as a download from the network's own
    Files, for the visitor's platform; a platform with no build has no
    button.** (2026-12-12, the owner.) WHERE THE FILES ARE: the folder
    `downloads` of the dock's own account in the Files service,
    `files.<network>/@home/downloads/` (never the deprecated `sites`): the
    archives, and THE LIST, `downloads.pjson`, a pjson document written
    and read with psio's own codec (`ui/downloads/pack.mjs` writes it and
    reads it back; `src/pjson.ts` reads it in the page): the program, its
    version, the commit, the date built, and for each file its platform
    and processor, name, size, SHA-256, how it is signed and whether it is
    notarized. WHY `home`: it is the dock offering its own program, the
    place is fixed (a page needs no setting to find it), and no new
    account is made; the cost is that the account `home` must hold fuel
    for the upload on a network that bills. THE PAGE reads the list
    through its own host (`/proxy/ipfs/@home/downloads/downloads.pjson`:
    the dock's `connect-src` is `'self'`), FOR AN ACCOUNT THAT IS SIGNED
    IN: a visitor's Home asks nothing of other apps (below, "Somebody who
    is not signed in"), so for a visitor the list is not asked for and
    the download's part is not shown, in the sheet and on the page of
    ways (which asks its own host who it is open as). THE BUTTON IS A LINK to the
    file's own address in Files, where the browser downloads it (Files
    serves it as `application/octet-stream`). WHICH PLATFORM
    (`downloads-core.ts` `platformOf`): `navigator.userAgentData` with its
    `architecture` where the browser has it, else the user agent; a Mac
    that does not say its processor (Safari, Firefox) is offered the one
    Mac build there is, on a button that says which processor it is for,
    or both to choose from. BESIDE THE BUTTON: version, date, size, that
    it comes from the network's file store (with its host), the SHA-256,
    and for a Mac build that is not notarized, that. "Other platforms"
    lists every build. NO BUILD: "Not built for <platform> yet. It is
    built from source." and the way to build it; no network list: the
    same, said of the network. A file whose entry is not well formed (a
    name with a path in it, a short hash) is left out. TO PUBLISH:
    `ui/downloads/pack.mjs` then `ui/downloads/publish.sh <api url>
    <folder> [--sign <key file>]`. FILES' LIMITS, read in the service: a
    file is cut in chunks of 1 MiB, two to an action and one such action
    to a transaction, so an upload is one transaction per 2 MiB; a node
    of a file holds 1,024 links (1,024 MiB in one node); a folder's
    listing is at most 262,144 bytes. The Mac archive (10.8 MB) took six
    transactions. Alternatives not taken: a link to a release page of
    another site (the network would not be the source, and nothing says
    what the file should be); the list as JSON (the tree's rule is pjson
    for app data); an account of its own for downloads.
42. **The network's name and logo are the network's: read from its
    Branding profile, checked, and shown in the bar and the sheet.**
    HOW A NETWORK IS BRANDED (found, not changed): the Branding service
    keeps a name (`setNetworkName`, an account-form name: lower case),
    a logo (`setLogo`, an image of at most 32 KiB kept in Files) and a
    profile document (`setProfileJson`: pjson, with `name`, `description`
    and `icon`, a content id). The bar had the account-form name from the
    supervisor and drew a letter. NOW (`src/brand.ts`, `brand-core.ts`):
    the dock asks `branding` for `networkProfile` through its own host,
    reads the document by its content id, CHECKS ITS SHA-256 AGAINST THE
    ID, takes `name` (one short line) and `icon`, reads the icon the same
    way and checks it too, takes it only if it is a PNG, JPEG or WebP by
    its first bytes, and shows it as a `data:` address (the dock's
    `img-src`). Both are kept on the device (`home.brand`) so the next
    load shows them at once. A network with no profile shows what it
    showed before. NOTHING OF THIS IS THE DOCK'S DEFAULT: no name or
    picture of any network is in the package. WHAT IS STILL STATIC: the
    manifest's NAME is the network's (the worker personalises it from
    what the bar shows, decision 28), but its ICONS, the favicon and the
    Apple touch icon are files of the package (the house mark), so an
    installed app has the package's icon, not the network's. PROPOSED,
    NOT BUILT: the worker answering the manifest's icons from the
    profile's logo (it needs 192 and 512 px PNGs, larger than `setLogo`'s
    32 KiB allows for the larger one, so the profile would name them as
    files); it changes what the worker serves, which needs its own
    review. The sign-in page reads `networkName` only; Www reads nothing
    of Branding.
43. **The first reason to install is said first, and as the person's own
    browser does it: "Keeps what is yours."** (2026-12-12, the owner: "you
    missed the number one reason! Browser's forget your data and limit
    storage.") ONE SOURCE, `pwa-core.ts` `keepsOf`, tested for each
    browser. SAFARI (iPhone, iPad, Mac): "Safari clears what a site has
    stored on this device when about seven days of using Safari pass
    without a visit to it. An app on your Home Screen [in your Dock] is
    not cleared that way…". ANOTHER BROWSER ON AN iPHONE: the same with
    "may" and "about a week" (it is WebKit too, but that the cap holds in
    it was not established). CHROME, EDGE and the other Chromium
    browsers: "… may clear what a site has stored on this device when the
    device runs short of room. The installed app asks <browser> to keep
    it, which it grants an installed app: it is then not cleared to make
    room…" (the dock asks with `navigator.storage.persist()` on install
    and at sign-in, decision 34; the old line "the browser is asked not
    to clear what it keeps" is folded in here and said nowhere else).
    FIREFOX: "… until you allow it to keep it ("Keep what is stored
    here", in Settings)"; nothing is said of what installing changes
    there. A BROWSER NOT KNOWN: nothing promised ("where the browser
    grants that"). CHANGED FROM THE OWNER'S WORDS, and why: "and gives it
    little room" is not said, and NO LARGER QUOTA IS CLAIMED of any
    browser ("is not cleared to make room", never "more room"): as far as
    is known an installed app's quota is its site's in Chromium and in
    Safari 17, and no measurement here shows otherwise. NOT VERIFIED ON A
    DEVICE, all of it: the seven days and the Home Screen exemption are
    WebKit's published policy; that Chromium grants persistence to an
    installed app is its documented behaviour; a headless browser
    installs nothing.

46. **Every app is used in Home, never at its own address** (the owner,
    2026-12-17: "all apps need to be done within home, not own address").
    The node answers a whole-page visit to an app's host by sending the
    tab to `home.<network>/@<app>/<path>`, so the dock hands the tab, or
    a new tab, to NO app's own address:
    - a link that asks for a tab of its own and names an app's place
      opens a tab AT THE DOCK'S ADDRESS for that place (its own app), or
      shows that app in the dock (another app): `desk.ts` `linkWay`,
      `tabAddress`; `ownTab` is the one place a tab is opened;
    - an app that asks for the tab (`leave`) gets it only if its host
      keeps its own address; for any other the page it names is a place
      in its frame (`appMayLeave`, `leaveInDock`).
    NOT CHANGED, and to be decided with the node's half: the line for an
    address that names AN ACCOUNT THAT IS NOT AN APP (an issuer's terms,
    a person's own site) still has its one link, "Open it", to that
    account's own address in a tab of its own (`strayWords`). If the node
    sends such a visit to Home as well, that link leads back to the same
    line.
    THE HOSTS THAT KEEP THEIR OWN ADDRESS are one list, the node's, said
    once: `desk.ts` `keepsOwnAddress` (the dock, the sign-in page's host,
    the vault, the front page, an invitation's page, and a node's own
    `x-` services).
    THE NETWORK'S OWN PAGES are framed without being in anybody's list
    (the owner, 2026-12-13: an app is trusted as the producers are where
    the producers speak for its account): an account the store does NOT
    list is framed where the chain says its account is owned, one owner
    above another, by an account of the producers' own (`roles-hooks.ts`
    `standingOf`, `arrive.ts` `isNetworksOwn`). The accounts service's
    page, "Account settings" in the account's menu, is shown that way, at
    `/@accounts/<account>/<tab>`. An app the store lists is the person's
    to add, whoever speaks for it (decision 45). ONE EXCEPTION: an app
    that a row of the dock's own account menu offers a page of (the one
    list, `roles-hooks.ts` `makeAccountWays`; `menuOffers`) is framed by
    the same rule WHETHER THE STORE LISTS IT OR NOT: the dock's own row
    ("＋ New shared account") opens its page at the press, with no "Add
    app" and no transaction. The owner's rule has no test of the store's
    list; "add it first" is the dock's narrowing for links, and a row of
    the dock's is not one. The rule is BY APP, not by the press and not
    by the one page the row names: a frame is an app's, and its page
    moves on inside it; and the address of that page must come up again
    on a reload, where nobody pressed ("An address that loads", below).
    For such an app `show` asks the chain where its account stands BEFORE
    the store's page (`arrive.ts` `asksStandingFirst`): the producers
    speak for it, and it is framed at the place asked for; they do not,
    or there is no such account, and it has its page in the store as any
    listed app has; the chain could not be asked, and the dock's line
    says only that, with "Try again", and nothing is framed
    (`unframedGets`). The row frames nothing by itself, and no other
    listed app is framed this way. A site of the network's
    own whose page does not come up in the dock's frame (its policy does
    not let the dock frame it) is not one of the dock's pages: the frame
    is taken away and the address has what it had before, the plain line
    or, for a listed app, its page in the store, under the line that it
    is not one of the person's apps (it never left their list: `Carried`,
    "silent"). NOT SHOWN ON A CHAIN YET.
47. **The apps' badges: a count on each icon, and a bell by the account's
    name** (the owner, 2026-12-19 and 20: "each app should have a badge on
    the home screen", "an Alert count that we can put in the tile bar by
    user name with a drop down menu"). Each app the person added is asked
    ONE thing, in the one form every app says its badge in (common-lib
    `src/badge.ts`; `rust/psibase_client_plugin/src/badge.rs`): its
    client plugin's `badge`, as that app's own view, on the dock's
    channel to it (`hooks-live.ts` `badgeChannel`, `badge-door.ts`);
    then its `badge_changed` is followed. No app is named in the dock's
    code, and there is no timer and no second ask.
    - The count on an icon is the app's own number. The bell's number is
      the notices NOT SEEN ON THIS DEVICE; opening its list is seeing
      (`badges.ts`). A notice's two lines are the app's, put in as text
      under the mark and the listed name, which are the dock's
      (`alerts-panel.ts`); its press shows the app at the notice's
      place, which is never outside the app (`placeOf`).
    - THE CHAIN'S TIME says how long ago a notice is and when one stamped
      later has come; the device's clock is never read for it. The host
      passes a block's time to client plugins only, so the dock's own
      plugin follows the chain's head and says it (`client-plugin/`:
      `chain_time`, `chain_time_changed`; `chain-time.ts`). UNTIL IT
      IS KNOWN NO APP IS ASKED AND NOTHING IS SHOWN: no count, and no bell
      that would say there are no alerts. A LIST THAT STANDS OPEN GOES ON
      SAYING HOW LONG AGO BY ITSELF: at a later time by which a notice in
      it says another age ("now" is "1m") it is drawn again, and at no
      other block; nothing in the page counts time (`badges.ts`).
    - Whose: the account in use (a role's, under a role), once the store
      has said the account's apps and its settings were read; nobody
      while signed out, or while the device and the account have parted
      (`badges-home.ts` `followPlan`).
    - A device keeps, for each chain, account NUMBER and app, how far it
      announced and how far the person saw (`home.badges.v1`).
    - A notice that is new while the window is out of sight is raised as
      the system's notification, titled with the app's listed name
      (`notify-core.ts`). The browser is asked only by a press on the
      switch "Notifications": in Settings, General, and at the top of the
      list while the person was never asked. Under it one switch for each
      app, one of the account's settings (`HomeSettings.badges`: only
      those turned off are written): off, that app is asked nothing and
      has no count and no alert.
    - A NODE AT ITS LIMIT, OR A CONNECTION THAT IS LOST (the owner: "if
      the server runs out of websocket room; then the client needs to
      revert to a refresh on action/navigation rather than live
      updates"). The dock's own host was connected and says it is not any
      more (`host-link.ts`, the judgment the fuel bar goes by): no block's
      time and no app's event comes by itself. What is shown is then
      brought up to date AT A MOMENT and at nothing else: the page's start
      for whoever is signed in, another account or role in use, the list
      of alerts opened, an app opened or brought forward. At a moment the
      head's time is read by ONE ordinary request of the dock's own
      origin, `/common/tapos/head`, with common-lib's own reader
      (`tapos.ts`), and when it was read each followed app is asked
      `badge` once more. Never on a clock; a request that fails is not
      made again and nothing is known by it; a moment while a request or
      an app's ask is under way starts no second one; the time only goes
      forward. While the host is connected a moment requests nothing and
      asks nobody: the plugin's road is the one (`chain-time.ts`,
      `badges.ts`).
    - NOT LIVE IS SAID BY THE ONE SIGN THE DOCK HAS FOR "NO NETWORK": the
      fuel's line without its green (`dock.css` `.fuel.off`, its tip "No
      network"). The list of alerts carries the same line under its title
      while what it lists is as of a moment (`alerts-panel.ts`). No
      sentence says it.
    Alternatives not taken: the supervisor telling pages the chain's time
    (it tells no page: only plugins); the device's clock; asking the apps
    again on a timer; reading the head by request while the plugin's road
    works; a mark of its own for "not live" beside the fuel's line.

## An address that loads (gofractally/psibase#2740)

The dock writes an app's place into its own address as the app has it:
`home.<network>/@auth-multi/new.html`. That address is loaded by itself on
a reload, from a bookmark, and by whoever it is sent to. Whoever answers
it answers with the dock's page, WHATEVER THE PLACE ENDS IN:

- **The node.** The dock's site is a single page (`site-settings/_spa`),
  and it lists `/@` as its routes (`site-settings/_routes`;
  `packages/user/Ipfs/SITES.md`, "Settings"): a path that names no file of
  the site and begins with `/@` is the dock's page. Before, only a path
  whose last name has no ending was, and `/@auth-multi/new.html` was the
  node's plain "Not found".
- **The dock's worker** (`ui/src/sw-core.ts`), where a browser has it: the
  same lines of the same file, taken in when the worker is built (the
  folder is a source of the page's build: `ui/package.json`).

Nothing of how an address is written or read changed (`desk.ts`: `address`,
`parse`), so no address anybody holds changed.

Held by `ui/src/address-loads.test.ts`: each address the dock writes, for
places with and without an ending, against the worker's own rule and
against the node's as `ui/src/test/node-site.ts` mirrors it. On a node:
`ui/e2e/address-reload.mjs` (reload, a new tab, Back and Forward, a place
with no ending, a missing file, another single-page site).

Not answered alike, as before: a place no site can have as a path (with
the app's name more than 16 names, a name of over 255 bytes, an encoded
control character) is the node's "Not found" loaded by itself, and the
dock's page from the worker.

## Ways to use the network (`/ways.html`)

One page that says the three ways in and what each costs: **Web**,
the installed app under the device's name for installing (decision 39),
and **Desktop app** (`rust/node/psibrowser`),
ONE card that holds its three modes, **Light**, **Full State** (marked
"Not built into the app yet.", with no claims of its own and no way to
start it) and **Full Validator** (decision 39). Every word is in
`ui/src/ways-core.ts`, held by `ways-core.test.ts` to what is built: the
web and the installed app trust the provider for everything; light mode
checks pages and code against the chain and takes the word of a provider
for queries (the provider is named with the network's host each time); the Full Validator runs every transaction itself, asks nobody and
needs the bandwidth, the disk and the most work. The desktop card has the
download for the visitor's platform where the network published one
(decision 41: the sheet's same block) and "Build from source" with the
path (`#way-build`, where "How to build it" leads).
The installed card has, beside what is gained, HOW IT IS INSTALLED on the
browser and device in hand: the same component as the dock's sheet and
Settings (decision 32; the page carries the dock's manifest so that a
browser offers its question here too). The table has a column for each
level a device can be at, and says why Full State has none.

- A DOCUMENT OF ITS OWN on the dock's host (`ui/ways.html`, `src/ways.ts`,
  `src/ways.css`), not a part of the dock's page: it has no bar and puts
  nothing in one. It holds no session and reads two public things of the
  network: its name and logo (decision 42) and the list of downloads
  (decision 41). When the browser's install offer or the list arrives
  after the page was drawn, ONLY THAT PART is drawn again: the reader is
  not moved, and an address that names a part scrolls there once.
- Reached from Settings ("Ways to use <network>") and from the sheet
  "Improve your experience" ("How to build it", on a computer); back with
  "‹ Home".
- The dock's worker keeps it with the shell (it is a file of the build),
  so it opens with no network.
- It marks the way in use "You are here" and the one above it "The next
  step up", by the dock's own reading of the level (decision 39,
  `levelOf`): the program's user agent, the mark of its light mode on
  this page's own reply (`Psibase-Light`), the display mode, else a tab.
- The build gives the host one style sheet, so every rule of this page is
  under `html.ways` with `w-` classes; checked in headless Chromium at
  375, 440 and 1280 px in both schemes (no sideways scroll, 17 pt text on
  a phone, nothing under 13 pt, presses 44 pt, contrast at least 4.5:1)
  and that the dock's own page is not restyled.

## Installed as an app: what a person meets

- **Chromium (Android, desktop).** "Improve your experience" (the bar's
  item, or the first row of the network's panel on a phone: decision 38)
  opens the sheet, whose first card shows how and has "Install
  <network>" once the browser has offered its question. Or Settings,
  "Install <network>", which shows the same. The installed app shares
  the browser's storage: it is signed in as the browser was.
- **An iPhone or iPad.** The same sheet, with the Share sheet's three
  steps shown (decision 32). THE INSTALLED APP HAS STORAGE OF ITS OWN, apart from
  Safari's, so its first run is the dock signed out: "Welcome", "Sign in".
  That press is the network's sign-in page (the supervisor's host, shown
  inside the app's window with the system's small bar, because it is
  outside the scope); the person names the account and confirms with the
  passkey, which the device's keychain has for every browser and app, and
  is back in the dock. Signing in with the passkey is all there is to do.
  (The owner has decided the vault's secret will come from the passkey, so
  that the same keys, and later the same settings, are there too; that is
  Vault work, not built here.) NOT RUN ON A DEVICE: see
  `demo/README.md`, "By hand".
- **An invite's link** (`invite.<network>/i/<id>#secret`) is another
  origin: no installed app can claim it. Android and desktop Chromium: it
  opens in the browser, the accept page makes the account there, and the
  installed app, which shares that storage, is the new account the next
  time it is opened (`launch_handler: navigate-existing` lets a Chromium
  that captures links bring the existing window to the address instead of
  opening a second). An iPhone: the link opens in Safari, and the account
  is made THERE; the installed app does not learn of it. The person opens
  the installed app, presses the account, "Log in to another account", and signs in
  as the new account with its passkey. Not built: a way to hand an
  invite's link to the installed app ("Have an invite link?" on its
  sign-in page, which would run the accept page inside the app). Until
  then an iPhone's first account is best made in the installed app: an
  invite opened from Invite's "Use it on this device" there stays in it.
- **What installing does not change:** each app is still its own origin
  in a frame; approvals, the vault's passkey rules and the gate are as
  they were. WebAuthn in a Home Screen app works on iOS 16 and later as
  in Safari; older systems were not considered.

## What is cached, and what a launch costs

Measured on a copy of the demo chain (`perf/pwa-measure.mjs`: a browser
started on a profile on disk, Home and then Forum, the Wallet and Favor
opened in the dock; every request counted at the wire, medians of three).

| Warm launch (everything seen before) | requests before | after |
|---|---|---|
| Home (to the first quiet 30 s; includes the bar's figures) | 37 | 38 |
| Forum opened | 14 | 11 |
| Wallet opened | 11 | 7 |
| Favor opened | 17 | 14 |

- **What mattered: the apps whose sites are in Files were asked about
  every script and style on every open** (a 304 each). Files now answers a
  file whose address names its content (a bundler's hashed name under
  `assets/`, or `?v=<its id>`) with `max-age=31536000, immutable`, as
  `sites` always did (`Ipfs/query-service/src/site.rs`, the same rule in
  the same words). The page that names them, and a plugin's
  `client/client-plugin.wasm`, are still asked about each time (ETag, 304).
- **Home itself gains little on the wire** (its scripts were already kept
  forever by `sites`): the worker takes away the page's and the opener's
  own requests and adds the check for a new build. What it gives is the
  shell without waiting for the node, and the shell without a network.
  Chromium still sends one conditional request for the page when it has
  to start the worker (it races the network against a worker that is not
  running); it is not waited for.
- **Wasm plugins are compiled as they arrive** (`compileStreaming`, in
  the supervisor's host) from the browser's HTTP cache after one 304, so
  megabytes are neither sent nor, where the browser keeps compiled code,
  compiled again. Not changed.
- **No service worker for each app.** After the change above an app's
  frame costs one conditional request for its page, one for the shared
  library and its queries. A worker per app would save the first of
  those and cost a worker's start in every frame of every origin, plus
  an update story per app. Not warranted by these numbers.
- **Not done:** the supervisor's frame is made when the node has said who
  is signed in; making it earlier would save one round trip on a slow
  line and is `carry.ts`'s to change. A browser start asks each app's
  host for permission again before its plugin and its queries
  (preflights: kept two hours, but only while the browser runs).

## The dock's session serves every app (decision 2)

Decided by the owner on 2026-12-10, overruling the round per app that this
section used to argue for and against. Being signed in to Home is enough for
every app in the dock.

**Why the round existed, mechanically.** Three things are kept apart, by
three keepers:

- *The session cookie* (`__Host-SESSION`) is one host's alone: the `__Host-`
  prefix forbids it a domain. Signing in at `home.<network>` gives `home`'s
  host a session and no other host one. On a node that gates (its
  `x-http/identity_gate` is on), the http service serves a PAGE LOAD of an
  app's host only to a visitor with a session at that host, so that every
  request is paid for by somebody (gofractally/psibase#2328), and sends
  anybody else to the sign-in page, which no frame shows.
- *The supervisor's records* (its own origin's storage: which account each
  app is entered as on this device, the account's token and key) are what a
  page can DO as an account. The older supervisor path serves an app's page
  as whoever THAT APP is entered as, a record the sign-in page writes at
  "Continue as".
- *The dock's own check.* An app's page told the dock who its own host said
  was signed in (`/common/whoami`), and the dock took the page away and
  showed "Open <App> as <you>" when that was not its account.

Measured before the change (`demo/e2e/dock-walk.mjs clean`, Chromium): two
presses and seven top-level addresses per app (eight for the Wallet), again
for each app after a switch.

A CORRECTION to what stood here: the demo chains do not lift the gate "for a
local client". Their nodes run with the gate OFF (`identity_gate` answers
`{"required":false}`, the default; a local client skips a gate that is on
only by sending `x-psibase-local`, which no browser does). So on the demo an
app's files were served to anybody and the round was asked for by the dock
alone; a network with the gate on also had the node's redirect behind it.

**What is built** (four parts; each is needed, and none sets a session at an
app's host):

1. *The dock asks for no round* (`ui/src/main.ts`). An app's frame is loaded
   at once. What a page says of its own host's session is not acted on, the
   note and its button are gone, and nothing is held back for it. A page
   that does not come up at all is said so ("<App> cannot open inside this
   page", with its own tab as the way), with no button for a round.
2. *In the dock a page's account is the dock's* (common-lib `account.ts`).
   `account.current` is who the dock said it is signed in as, heard from the
   dock's window at the dock's origin and from nowhere else; the app's own
   host is not asked, and nothing is told to the dock. Every call names that
   account and goes through the dock's one supervisor, which makes it only
   as that account (`carry.ts`, Supervisor `host/shell.ts`). The library is
   the node's own (`/common/common-lib.js`), so every app has this without
   being built again.
3. *Under the dock the older supervisor enters the app as the dock's account
   itself* (Supervisor `ui/src/supervisor.ts`, `seedFromDock`). Favor's page
   (and any page that calls `getSupervisor()`) is served by a supervisor
   frame under its own page, as whoever the app is entered as. When the
   browser lists that frame's ancestors as exactly the app's page and, at
   the top, `home`'s, and the app is not entered as the account `home` is,
   the frame tells the plugins so before it serves the page, as the sign-in
   page does at "Continue as" (`login-for`, then the device's public
   record). No press, no navigation. The record is the device's: the app at
   ITS OWN ADDRESS is from then on entered as that account too.
4. *The http service serves the document of a frame of the dock on the
   browser's billing identity* (`packages/system/HttpServer/src/HttpServer.cpp`,
   `dockFrameDocument`). Every host of the network already receives
   `__Secure-VISITOR`: who to bill, never somebody an app may act for. A GET
   navigation whose destination is a frame, asked by `home`'s page (the
   browser's `Sec-Fetch-*` labels and the origin it reports), is served
   when the request is billable, charged to that identity, with NO USER
   told to the service behind the host: as what the framed page then loads
   from its own host has always been served. Nothing is set. On the demo
   chains (gate off) this part changes nothing; it is what makes the rest
   work on a network that gates.

*And an approval page takes the dock's account too* (a regression of part 1,
found the same day by the invite's walk and put right). The Wallet's
approval page drew nothing of a request unless ITS OWN HOST said
(`/common/whoami`) that it was entered as the account the request was made
as; with no round nothing enters that host, so it said "The wallet is open
as nobody here" with no way on, and "Create invite" stalled. In a frame it
now asks the library (`Tokens/ui/src/approve/main.ts hostAccount`,
`account.refresh()`): in the dock that is the dock's account, as the dock
said it from its own origin; the request is read, and the answer given,
through the dock's one supervisor as that same account, so what is shown and
what is approved are one account's. At the top of a tab of its own it asks
its host, as before. Profile's approval page already went by the plugin's
state (the dock's account in the dock) and needed nothing. The rule itself
(`ask.ts mayDraw`: only for the account the request was made as) is
unchanged. `demo/e2e/invite-walk.mjs` now signs in at the dock alone,
asserts the wallet's host is entered as nobody before and after, and fails
if the approval is not reached.

**The threat model, before.** An app's page could act as an account only
after the visitor chose that account for that app at the network's own
sign-in page ("an app learns of an account only at the visitor's word"). Its
host then held a session, so the app's own service could answer its page as
the user. One app's page could not use what the visitor had at another app's
host (requests between app hosts are refused). What a page could do as the
account was held by the supervisor: its own app's actions signed unasked,
anything else asked of the person (transaction approval, per-plugin
permission prompts).

**After.** What changed is one sentence: OPENING AN APP IN THE DOCK IS THE
VISITOR'S WORD for that app, for the account the dock shows.

- *Who can be opened this way:* only what the dock frames, which is the
  network's own list held to what is installed (decision 3, and "What the
  dock will and will not show"). An account's site that is not in the list
  is never framed, never told who is signed in, and never entered.
- *What an app gains:* nothing it did not have after the round. Its page
  reaches ITS OWN plugin as the dock's account, under every check the
  supervisor makes: its own actions unasked, a transaction other apps'
  plugins joined only with the person's approval, a standing permission only
  when granted, account-control services never. No token, no key and no
  other app's data reaches a page. The approval page, the 1.2 s hold and
  "Not now" are as they were.
- *What an app loses:* a session at its own host. In the dock its host
  answers its page as nobody, so a page that fetched as the user with its
  host's cookie gets a signed-out answer; the account's own data comes
  through the plugin (`DOCK-APPS.md`, 2). The node tells the app's service
  LESS than before.
- *What the node gives up:* a frame's document is served without a session
  at that host. It is asked for by the dock's page only (any other app's
  page, a request that does not say which page asks, a POST: refused, as
  before), it is billed, the asking page cannot read it, and the same
  address at the top of a tab still goes to the sign-in page. A browser
  with a billing identity could already load everything else of an app's
  site; the document adds nothing to that.
- *The billing identity may be a guest's.* Measured: after a sign-up the
  cookie still names the guest the passkey was before it had an account,
  until the next sign-in. The gate has always read that as billable, and the
  http service does not require an account's name there. It is the dock that
  shows no app to somebody without an account.
- *Framing.* The dock shows an app's page whole, in a frame it made for the
  app's own origin, under a bar that names the app; an app's pages allow no
  other page to frame them (`frame-ancestors 'self' home.<network>`); the
  frame's sandbox lets it neither navigate the tab nor open a window.

**What it gives up, said plainly.**

- A person can no longer use one account in the dock and keep an app apart
  from it there. (At the app's own address they still can, for a page that
  uses `clientPlugin()`; for a page on the older supervisor, part 3 moves
  the app's own address to the dock's account too.)
- An app whose host is entered as ANOTHER account (the person once opened it
  at its own address as somebody else) is no longer taken away: its page
  runs as the dock's account. A page that broke the rule and fetched its own
  host as the user would there show the other account's data under the
  dock's name. None of the listed apps' pages was found doing so; the dock
  cannot check it.
- Compromise of the dock's page was already compromise of every app's view
  through the one supervisor; nothing is added. Its page holds no token and
  no key, as before.

**What remains.**

- *Firefox* (a browser that does not list a frame's ancestors): part 3 does
  not apply, as the older supervisor answers no page in the dock there at
  all. Favor in the dock needs `clientPlugin()`; so does the wallet's own
  older part. Parts 1, 2 and 4 do not depend on it.
- *Safari*: not run. Part 3 reads `location.ancestorOrigins`, which Safari
  has; where Safari keeps a frame's storage apart, the supervisor frame
  under an app's page does not see the dock's records, and Favor would show
  its own "Connect". Not verified either way.
- *A node from before part 4, with the gate on:* every app shows "<App>
  cannot open inside this page" and its own tab as the way. Both node
  implementations run the same http service (it is a chain service), so
  there is one place to change, and it is changed.
- *The node's bill.* The dock's account (or the guest's identity) pays for
  the documents of the apps it opens. An account's usage limits are what
  bound it, as for every other request.
- *A sign-up leaves the billing cookie naming the guest* (above). That is
  the sign-in pages' to put right; nothing here depends on it.
- *An invite's accept page on a network that gates* (not built; no rule was
  added for it). The person who opens an invite's link has no account, no
  session and, in a browser new to the network, no billing identity. With
  the gate on, the http service (a) serves the accept page's document and
  the Invite service's own requests to such a visitor only if `invite` made
  itself public (`setPublic`: its requests are then the app's to pay for),
  and (b) NEVER serves what a signed-out page asks of another service
  through its host: `servedSignedOut` refuses every `/proxy/…`, and the
  accept page pushes its transaction, signed by the invite's key, through
  `/proxy/transact/push_transaction`. On the demo that works only because
  the gate is off. The SAME request at `transact`'s own host is already
  served to anybody (`gateExempt`: `/login`, `/guest-login`,
  `/push_transaction`, "which carry their own signature"), so what a gated
  network needs is small, one of: the accept page posting to
  `transact.<root>/push_transaction` itself (its page's policy and the
  browser's cross-origin rules permitting); or the http service treating
  `/proxy/transact/push_transaction` as it treats that address at
  `transact`'s host, which exposes nothing that is not exposed already.
  Neither was built: there is no gated chain with Invite on it to prove it
  on (`demo/gate` has none), and the http service is every app's.
  `transact` verifies the transaction's signatures either way.
- *"Account & keys" and the approval pages on a network that gates*: by
  design they need nothing more (the approval page's document is a frame of
  the dock, part 4; the sign-in page is the supervisor's, which the gate
  has always served). Not run with the gate on: `demo/gate` was not given
  these builds.

**The runs that prove it** (2026-12-10, Chromium; `demo/e2e`):

- `shell-walk.mjs`, `welcome-walk.mjs`: a new account opens every app of
  the dock, and each step of the welcome, with no note, no press and no
  visit to another host; after adding an account and after switching back
  too. Favor's own page says "Good to see you, <account>" with no "Connect".
- `gate-walk.mjs`, on a chain whose identity gate was turned ON
  (`demo/gate`, port 8197): with the http service of before, every app's
  frame is sent to the sign-in page and the dock says it cannot open here;
  with part 4, a new account opens Forum, the Wallet and Favor with no
  round, each signed in. And the http service, asked with the browser's
  cookies: the dock's frame served and no cookie set; the same address at
  the top, a frame asked by another app's page, one that does not say who
  asks, a POST, a browser with no billing identity: all refused or sent to
  the sign-in page as before; the app's own host says nobody is signed in.
- Unit tests: common-lib `test/account.test.mjs` ("in the dock the account
  is the dock's…"), Home `desk.test.ts` (`whyNotShown`).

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
   still works. It knows by one sign (`desk.ts whyNotShown`): the browser
   did not say who asked for the dock's own small frame
   (`document.referrer` there is empty: a browser setting). Where the header
   is taken off on the way (an extension, a proxy) the dock cannot tell, and
   says "<App> cannot open inside this page" with the same link; the
   browser is not blamed. There is no round to try first any more
   (decision 2).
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
| A welcome is started only by the invite's accept page (`/?welcome=<inviter>&invite=<id>`, checked against the invite's record); an account made by the plain sign-up gets none by itself | Nothing but an invite says who invited an account | The sign-up page sending its new account to `/?welcome` (no inviter: Profile's step alone) |
| Favor's welcome page shows no line "Favor @inviter showed you" and offers a fixed 200 PSI | The line is drawn only from the balance Favor has between the two accounts, and nothing records one yet; without it there is no "same" to return, so the page offers `DEFAULT_OFFER` (`Favor/ui/src/goodwill.mjs`) | The invite recording its favor in Favor (in work); the page then shows it and offers the same |
| In Firefox, Favor shows its own "Connect your psibase account" in the dock | Favor's page uses the older supervisor, which answers no page in the dock where the browser does not list a frame's ancestors ("The dock's session serves every app", part 3) | Favor's page moving to `clientPlugin()` |
| In Firefox, the Wallet's own page stays empty in the dock. (The wallet's approval page and everything that asks the wallet still work.) | The wallet's page still uses the older supervisor in a frame of its own, which has no session where the browser keeps a frame's storage apart | The wallet's builder moving its page to `clientPlugin()` only |
| In Firefox, the dock shows "Welcome" and Sign in although they are signed in to the network, and they press Sign in once | The dock cannot see the network's sign-in where frames' storage is kept apart | Nothing planned: one press |
| An app shows a coloured letter until it was opened once in this browser; some apps always do | The dock shows the icon an app's page carries in itself and asks no host for one. Wallet, Files, Contacts and Favor carry none | Each app's builder adding an icon to its page (`<link rel="icon" href="data:image/svg+xml,…">`) |
| A text screen in the Terminal that needs the wallet's approval is told so and not shown the approval there | The Terminal's screens are held to a narrower rule than an app's page (decision 15) | The owner's decision whether a text screen may have the wider rule |
| A window of another network opens as a separate browser window, after the dock's own question each time | That page must be signed in on its own network, which a frame cannot be; the dock asks so that nothing opens unasked | Nothing planned. Remembering a yes per app and host is possible |
| In Firefox, that window could send the dock's tab to another address | Measured: Firefox lets a window navigate the top of the page that opened it, also when a frame opened it | Accepted (DOCK-APPS.md section 7); nothing planned |
| The answer after a payment reads "paid" with no transaction id | The browser's key store hands back the block, not the id | The key store's side returning the id (Supervisor) |
| Safari: nothing here is verified | The demo's `.localhost` names rule Safari out; no run on Safari itself | A run by hand on a network under a name Safari accepts |
| An app cannot be closed or unloaded | Left out on purpose (decision 3) | A decision; small |
| Files keeps one line of its own controls at the top of its page (search, upload) | Their header strips are gone in the dock (12-10: Files, Contacts; `data-dock-hide`); what a strip held that the person needs moved into the page | Nothing, unless the owner wants them elsewhere |
| An account with MORE THAN ONE PASSKEY has settings that do not open under the second passkey | Each passkey makes its own vault secret; the bridge between them (a wrapper kept with the passkey list) is not built (Vault README) | The bridge; a decision |
| The account's panel shows the account's name, not the name and picture of its profile | The dock does not read Profiles | A decision: one more read through a channel as Profile's view (decision 17) |
| "Fill now" for a new account answers "nothing was added" | A new account's fuel is full, or it has no balance to buy fuel with: the plugin's own answer, said in words. A fill that moves tokens was not exercised on the demo chain | An account with a balance and fuel used up |
| Which apps are open is not kept across a reload, and does not follow the account to another device | The open apps are a thing of the page's life (decision 3): a reload starts with the app the address names, and no other | A decision, if somebody misses it |

## What the dock will and will not show (the tightening of 12-09)

`SESSION-MODEL.md` beside this file says why. What a person meets:

- **Only the apps of the dock's list are shown in it.** An address that
  names any other account (`home.<network>/@<account>/`) gets one line, "…is
  not one of the apps here.", and a link that opens that site in a tab of its
  own. Alternative not taken: showing any account's site in a frame, as
  before; such a site was told who is signed in.
- **An app's page runs as the dock's account whoever its own host is entered
  as, or nobody** (2026-12-10, decision 2). Until then an app whose host was
  entered as another account was taken away, with a note and one press per
  app; that round is gone. What is given up is said in "The dock's session
  serves every app".
- **Another app's approval page is put on top only for the app in front**,
  and takes no press for 1.2 s after it appears. A background app's request
  is answered "not now"; it is not brought forward. Alternative: bringing
  the asking app forward, as before.
- **A background app's calls are still carried** (a wallet stays current
  while another app is in front); nothing is raised for it.
- **When the account changes, every app's frame is discarded.** After a
  switch in the dock the page is loaded anew, at the same address
  (decision 18). If the account changes in
  another tab, the dock notices from the supervisor, tells no app, drops
  every frame and starts again as the account signed in now.
- **An app that cannot open here** is said so without blaming the browser,
  unless the browser really says nothing of who asks. No round is offered.
- **Every page a frame of the dock shows was loaded by the dock, and says
  so** (`ui/src/slot.ts`; the owner, 2026-12-13: a frame does not go to
  another page without the dock, so that the dock can stand for every page
  it shows). The dock cannot read where a frame is. The rule, per frame
  (an app's slot, "Account & keys", and the approval window's frame), with
  the page library's side in common-lib `dock.ts`; every message carries
  `dock: 1`:
  - *The dock starts a load by making a frame*: when an app is first
    shown, when the person reloads it, and for each `go` it takes. As it
    makes the frame it makes a fresh random word W (192 bits) and notes the
    path it started.
  - *The word is for that load only.* Counting the frame's `load` events:
    at the first the dock posts `{type:"word", word}` to the frame's
    window for the app's origin only (the browser hands it to no document
    of another origin). At any later one (the frame moved itself, loaded
    itself again, or the browser moved it) nothing is posted, W is dead,
    and the slot is covered at once: "<App>'s page left for another page."
    with "Reload <App>", which makes a new frame at the last place the dock
    loaded. Such a page has no say: its `route`, title and requests to open
    things are not taken.
  - *A page may ask for it:* `{type:"ask-word"}` (the library asks once as
    it starts, so its hello is as early as before the word; one that starts
    after the load never heard the post). Answered only to the frame's own
    window at the app's origin, only while the frame has loaded no more
    than once, W is alive and no hello has come with it yet. The dock never
    posts it again by itself.
  - *Shown only for* `{type:"hello", word, path}` from the frame's own
    window, at the app's origin, with W and exactly the path the dock
    started: pathname, query and fragment, both sides read as the browser
    reads an address at the app's origin (`new URL(path, origin)`), so a
    path the browser encoded its own way is the same path and one that
    reads as another origin's is none. W with another path, or with no
    path, is refused: W is dead and the slot covered. A hello with no word or another word is nothing; a page built
    against a library from before the word stays covered, and after 2.5 s
    from the load the dock says the app cannot open here. Until the hello
    nothing of the frame is drawn and no press or key reaches it.
  - *What the word proves, and what it does not.* Until the page the dock
    started has greeted, the document that asks for the word may not be
    that page: it may still be the OLD page, where a dock sets a new
    address in an old frame (this dock makes a new frame for each load it
    starts, so none is in the window), or a page the started one moved its
    frame to before greeting (the dock counts a load only when the browser
    reports it). It gets W. The path check stops an honest page, or any
    page on the stock library, there: its hello says its own path. A page
    that lies about its own path is stopped only by the node's per-load
    hash check. The word alone proves the origin, never the page.
  - *A limit of the load count.* A frame that leaves before its first load
    completes makes the next document the "first load": the browser
    reports one load, of the document the frame ended at, and the word is
    posted to it. The path check refuses it unless it is at the same path.
    So a page that changes its own address before its hello (a
    `replaceState` as it starts, a redirect inside the app's host by the
    node) is refused as well; the check is not loosened for it.
  - *Started at the path the node serves.* An app's site answers a folder
    asked without its last slash with a redirect to the path with it
    (`/account` to `/account/`), and the page there says the path it is at,
    which would not be the one the dock started. The dock cannot tell a
    folder from a file or a route by the path's letters, so for a path
    that does not end in a slash or a file's name it asks the node first,
    through its own host (`/proxy/<app><path>` and the same with the
    slash, at once; a redirect is answered there with a refusal that says
    so, a page with a refusal to deliver it): redirected and served with
    the slash, it starts the path with the slash, and the app's place and
    the tab's address say that path. Anything else is started as written.
    The answer is kept per app and path while the dock's page lives; the
    cost is one request before the frame is given its address, for such a
    path the first time (not for `/`). No answer within 1.5 s: started as
    written. A redirect that leads elsewhere (the node's gate, to the
    sign-in page) is not smoothed: the document there is not the app's,
    gets no word, and after 2.5 s the dock says "<App> cannot open inside
    this page." with the link to a tab of its own.
  - *A page goes on through the dock:* `{type:"go", path}` from the slot's
    own frame window at the app's own origin. The dock takes that frame
    away and makes a new one at the app's origin plus the path (a new word,
    that path), records the place and its own address as for a `route`, and
    shows it at its hello. Nothing is said to the page that asked: the new
    page's hello is the confirmation. A new frame, not a new address in the
    old one: a real load whatever the address (a fragment too), no old page
    left in the window, and no entry of the tab's history that belongs to a
    frame. A refusal is posted back, `{type:"refused", path, why}`, the
    path exactly as asked, and THE DOCK SHOWS NOTHING for it (the page's
    library says it in words): `bad-path` (not a path of the app: `//host`,
    a scheme, a backslash, too long), `not-your-slot` (names another app;
    the page that asks is covered, or was refused or left at any time, its
    frame loaded or not; an approval page), `keys-slot`
    ("Account & keys" asks for the tab with `want:"go"` and nothing else),
    `approval-open` (a question is over the app), `busy` (the page is not
    shown yet and its frame has not loaded).
  - *"Account & keys" has a second word.* To the frame it opened as its
    keys view, and to no other, the dock also posts `{type:"keys-open",
    word}` (a word of its own, for the supervisor's origin) when that
    frame's hello is taken, not at its load: a document that has not shown
    it is the page the dock started is told nothing. The page answers
    `{type:"keys-ready", word}`. The hello says a
    document of that origin at that path is there; the keys-open word says
    the dock chose to open it as its keys view. That slot is shown when
    both are back. The sign-in page draws its controls only after a
    keys-open, so loaded by an app in the app's own slot it stays blank,
    and covered.
  - *The approval window's frame* is under the same rule (a word, the
    path of the owning app's `approve.html`, one load; `slot.ts`
    `askPage`): nothing of its page is drawn, and it takes no press, until
    its hello is taken. A page there that brings neither, or moves itself,
    is never shown, and the window says nothing can be answered here.
  - One limit: the cover comes at the frame's `load`, the first thing the
    browser tells the dock, so a page that takes its frame elsewhere can be
    on screen from the other page's first paint until its `load`.

## Somebody who is not signed in

The owner's ruling (2026-12-13): "Home should frame the store, it frames all
apps, and the store is just an app"; and "in home with no user, the user drop
down becomes the call to signup/signin".

- **An app is framed for a visitor as for anybody.** At `home/@<app>/<path>`
  with nobody signed in, the app's page is loaded in a slot under the same
  rule as any slot (not drawn, no press, told nothing, until it says hello
  with the word of its load and the path the dock started), and its hello is
  answered with `account: null` and `supervisor: false`: NO USER IS GIVEN TO
  IT, and nothing of it is carried to a supervisor (`main.ts` `showVisitor`,
  `arrive.ts` `helloTo`).
- **Home names no app for this and decides nothing.** An app whose own host
  answers nobody (it made itself public: `http.setPublic`) comes up. Any
  other is sent to the network's sign-in page by the node; nothing of the
  place is drawn.
- **A visitor whose app answers only somebody is taken to sign in by the
  dock, and comes back to that place.** The owner's ruling (2026-12-19), of
  the line the dock used to stop at: "This should just take me to the signin
  page, not an error and after signin then redirect".
  - *What says so is the sign-in page, not silence.* Framed by the dock, the
    sign-in page shows nothing and asks the dock for the tab (Supervisor
    `sign-in/in-dock.ts` `leave`: `{ dock: 1, type: "account", want: "go" }`).
    The dock takes that as the signal only FROM THE SLOT'S OWN FRAME WINDOW
    and AT THE SIGN-IN PAGE'S OWN ORIGIN, both as the browser reports them
    (`main.ts` `signInAsked`, `arrive.ts` `signInAsksTab`), for a visitor
    known to be one and the app in front. NOTHING THE MESSAGE CARRIES IS
    USED, its address least of all. So the round starts about as soon as the
    frame has been redirected, not when the wait for a hello runs out. A
    page that only says no hello (a broken page of a public app) starts no
    round: the dock's line, as before.
  - *The round is the bar's own* (`main.ts` `sendVisitor`): the same call
    (`account.signIn`), the same address of the sign-in page, and the place
    to come back to is the tab's own address without its fragment
    (`placeForRound`), which is the dock's path for that app and nothing a
    link, a page or a message can point elsewhere. Meanwhile the dock says
    "<App> opens for somebody who is signed in. Taking you to the sign-in
    page." over the covered place, with no press.
  - *Once for a place* (`arrive.ts` `visitorRound`). The place the dock took
    them from is kept in the tab's own storage for ten minutes. Back at that
    place still nobody (the browser's Back, or a round they left), they are
    NOT taken again: a tab that sent them back every time could not be left
    by Back. The dock then says "<App> did not open here for somebody who is
    not signed in", pointing to the bar's call, at once (it was told where
    the frame is and does not wait to hear nothing); there is no press in
    that line: the call is the bar's, and it is the only one. Showing the
    line takes the record, so asking again (a reload, or coming to the place
    again) starts the round again. One document's asking is ruled on once.
    Signed in, the record is let go.
  - *Where nothing can be remembered, nobody is taken* (no storage in the
    tab, one that refuses, a place too long to keep): the line.
  - *Only for the app in front, and never for an account.* A frame sent to
    sign in behind another app or behind the welcome takes nobody anywhere
    until it is in front. Somebody signed in is never taken, whatever a
    frame asks.
  - *What a page of an app can do with this.* A page the dock frames for a
    visitor can send its own frame to the sign-in page, which then asks as
    above: the visitor is taken to the network's own sign-in page without a
    press of theirs, once for that place in ten minutes, to come back to the
    dock's address of that same app's place. It chooses nothing else, is not
    shown meanwhile, and gains what it would if the visitor pressed the
    bar's call with it in front. A page the dock has seen go elsewhere by
    itself (`slot.ts` `left`) has no say.
  - *Or the app's own page says so.* An app whose own host answers nobody
    too comes up for the dock's visitor and is told that nobody is signed
    in. Where it is for somebody only, its page asks the dock by the
    library's own call (common-lib `account.signIn()`, `signUp()`:
    `{ dock: 1, type: "account", want: "sign-in" }`; `switchTo()`:
    `want: "switch"`), pressed for or not: the words do not say which, and
    the dock does not ask. Heard FROM THE SLOT'S OWN FRAME WINDOW AT THE
    APP'S OWN ORIGIN, it is taken by the same function as the sign-in
    page's asking (`main.ts` `signInAsked`; `arrive.ts` `pageAsksSignIn`,
    `pageAskGets`): the same round, once for that place, only for a
    visitor known to be one, and all of the above holds for it. NOTHING
    ELSE THE MESSAGE CARRIES IS USED. From its asking on, the page is not
    drawn and takes no press and no key (`slotIs`): the dock's words are
    over its place, that it is taking them, or its line. So the app's own
    "Sign in", pressed again at the same place within the ten minutes, gets
    the dock's line, which points to the bar's call; that call starts the
    round whenever it is pressed. An account's page that asks gets the
    account's own panel in the bar, for the app in front, as before. While
    it is not yet known who is signed in, an asking gets nothing.
  - *What is not the dock's.* An app whose own host answers this browser
    while the dock has nobody comes up for the dock's visitor and may say in
    its own page to sign in, in its own words: while its page asks the dock
    for nothing, there is no round for the dock to start. So it is for a browser that
    was somebody here and signed out of the dock: it still carries the
    network's billing identity (`__Secure-VISITOR`), on which the node
    serves the document of a frame of the dock (`HttpServer.cpp`
    `dockFrameDocument`, described above), with nobody told to the app. The sign-in page's "Not now" leads where that
    page says (the network's front page, as this was written), not back to
    the dock.
- **The welcome has a way to the apps** ("Browse the apps"): the store's
  page, by the one name Home has for the store (`store.ts` `STORE_APP`),
  framed as above. The store's page draws its own cards.
- **A visitor's Home asks nothing of other apps.** Every address Home asks
  at for something of another app is made in one place (`asks.ts`
  `throughHome`), which has none for a visitor or before it is known who is
  signed in: the store's list and its pictures, the network's profile, the
  list of downloads, a slot's path. A test reads Home's sources and fails
  if such an address is written anywhere else (`asks.test.ts`). What a
  visitor sees of an app is that app's own page, framed, asking its own
  host. So the path a slot is started at is NOT asked of the
  node first (`frameFor`): it is started as written. A folder of an app's
  site named without its last slash is therefore answered with the node's
  redirect, the page there says another path than the dock started, and the
  slot is covered ("left for another page", with Reload). Not walked, and
  not mended: it needs the node to say how a path is served to nobody.
- **Nothing is kept** for a visitor: no place, no open apps, no settings.
- **The bar's account control is the call "Sign up / Sign in"** while nobody
  is signed in: the same button, in the same place (the bar is laid out as
  for an account, wide and narrow), one press to the network's own sign-in
  round with the tab's address to come back to. It is not a menu and opens no
  panel (`arrive.ts` `accountControl`). The network's button, which lists an
  account's apps, lists nothing for a visitor: with an app in front a press
  goes back to the welcome.
- **"You were going to @app … Sign in first" is gone**: the app's address is
  where the visitor is.

WHAT THIS GIVES UP, to be decided by the owner if it matters: for an account
the dock frames only apps the account installed, and an address that names
any other account's site gets a plain line and a link to a tab of its own.
For a visitor there is no list to go by and the node is not asked, so ANY
account that makes its host public is framed under the dock's bar at
`home/@<account>/`, beside the bar's "Sign up / Sign in". The page is told
nothing and can reach nothing of the dock's; what it gains is the look of
standing inside the network's own page.

Tested: `arrive.test.ts` ("nobody is signed in"); `asks.test.ts` (the rule
above); `ui/e2e/visitor.mjs`, a browser with no cookie against a node with
the gate on and the store public (its top comment lists the steps and the
chain it needs). The walk looks first whether the gate is on and runs
nothing where it is off; at every step where nobody is signed in it holds
that Home's host was asked to pass nothing on to an app and that the node
refused the browser nothing.

## Not done

- REVISIT (with the storage clean-up): Bridge's front page is refused by
  the path check, and its slot covered, when the tab's session storage
  holds the mark `bridge:left` (Bridge `ui/src/main.tsx:30-35`: it then
  does `location.replace("/send" or "/history")`, a load the dock did not
  start). The mark is set only on a page of Bridge's own host, before a
  trip to another app (`ui/src/app.tsx:325`), so it takes a person who did
  that in a tab and then opens Bridge in the dock in the same tab. No walk
  of Home's reaches it (they use Bridge's host only for a test page);
  Bridge's own `bridge.mjs` has steps under the dock and was not run
  against this rule.
- The wallet's page still makes a supervisor frame of its own for the parts
  of it that use the older supervisor. Every other frame of the supervisor's
  host on the tab is the dock's one. The walk asserts exactly that. Where the
  browser keeps a frame's storage apart, the wallet's own page does not come
  up in the dock until it is moved.
- Where the browser keeps a frame's storage apart for each top-level page
  (Safari, and Firefox), the dock is not entered by itself: the person presses
  Sign in, once. (A press is never taken for the dock's own quiet try:
  Supervisor `sign-in/quiet.ts`.)
- `ui/e2e/home.mjs` walks the one bar and a new account's welcome
  (2026-12-13), in Chromium with frames' storage shared. It has not been
  run since with frames' storage kept apart (the suites' Safari switch).
  It puts the apps it opens on the store's pre-added list while it runs
  and sets the list back when it ends. The walk of the bar itself is
  `demo/e2e/shell-walk.mjs` in the Forum demo.
- The safe areas (`env(safe-area-inset-*)`) are measured in Chromium with
  a notch and a home indicator emulated, at 375, 393, 430 and 440 wide
  (`demo/e2e/pwa-walk.mjs` step 7), and have not been seen on a device.
- Nothing of "Installed as an app" has been run on an iPhone, an Android
  phone or an installed desktop window: the walk runs a headless
  Chromium, which is told it is the installed app. `demo/README.md`, "By
  hand", is the list for a person. The same holds for the shown how-to
  (decision 32): `e2e/improve.mjs` tells Chromium it is an iPhone's
  Safari, a Mac's Safari, Android Chrome and Firefox, and makes the
  `beforeinstallprompt` itself (a headless browser offers none). That
  each drawn example matches what the real browser shows today, that a
  real browser's question comes up on the button, and VoiceOver's reading
  of the stage have not been checked by anybody.
- `demo/e2e/pwa-walk.mjs` (the Forum demo's walk, outside this tree)
  still reads the invitation card and its "Not now" (`__home_pwa.later`,
  `.card`, `#pwa-card`, `#pwa-level`), which are gone (decision 38): its
  steps for them have to be replaced by `e2e/improve.mjs`'s before it
  runs against this build.
- Safari, iOS and Firefox have not been run. `ui/e2e/home.mjs` runs in
  Chromium.
- The apps' badges (decision 47) have not been walked on a node. The
  page's part is held by unit tests with a played Carrier and played
  plugins, the dock's plugin by its own tests with a played host, and the
  made-up-data page by walks. A node at its limit has not been met by
  the dock in a browser either: there the host's socket is closed a
  moment after each start, so the dock's host says "live" and then "not
  live" at each of its tries, and a start where no message came before
  the close is not "lost" until the next try (the head is read then).
  Whether an app's plugin answers `badge` with what the node says at
  the ask, and not with what it last heard, is each app's half: it
  decides whether a moment shows anything new of that app.
  Where the fuel is not known, or the network does not bill, the bar
  has no fuel line and so no sign of "no network"; the list's title
  carries it all the same. On a chain where no block comes, no time is
  known until one does. A browser that raises
  notifications only through its service worker (Chrome on Android)
  raises none. A notification stays up when its app says the notice no
  longer.
- Bridge appears in the list only where its package is installed and
  its page allows the dock to frame it.

## Run the tests

The walk's asking app stands at an account of its own, `shop7walk`, which
the walk makes: it stores the app's folder in that account's files, lists
it in the App Store as the account (the dock shows only listed apps), and
pre-adds it while it runs. Any chain with the App Store will do.

```sh
cd packages/user/Home/ui && yarn vitest run
cd packages/user/Supervisor/ui && yarn vitest run
cd packages/user/CommonApi/common/packages/common-lib && yarn test
# an address that loads (#2740): `src/address-loads.test.ts`, `src/sw-core.test.ts`; on a node with no test flag,
# kept by packages/system/MultiAuth/ui/e2e/chain.mjs (its head says how it is started): `[ENGINE=webkit] node e2e/address-reload.mjs`
# decision 40 (shown or not): Home `src/desk.test.ts`, common-lib `test/dock.test.mjs`; in a browser, against a
# chain with sign-up open: `node e2e/front.mjs <port>` (PSIBASE_HOST, PSIBASE_SCHEME as for dock-apps.mjs)
# decisions 32, 38, 39, 41, 42, 43 ("Improve your experience", its sheet, the shown how-to, why the browser has
# not offered, the download, the network's name and logo): `src/pwa-core.test.ts`, `src/ways-core.test.ts`,
# `src/install-core.test.ts`, `src/downloads-core.test.ts`, `src/brand-core.test.ts`; in a headless Chromium told
# which browser and device it is (1280, 701, 390 px, both schemes, an iPhone's and a Mac's Safari, Chrome on
# Android, Windows and a Mac, Edge, Samsung Internet, Firefox, a made `beforeinstallprompt`, a broken manifest, no
# worker, an installed app's answer, reduced motion, the installed app): `node e2e/improve.mjs <port>` (the same
# environment; SHOTS for its pictures). ITS CHAIN must be branded (a Branding profile named Psinet with a 128 px
# logo) and have a download published at @home/downloads (ui/downloads/publish.sh).
# decision 47 (the apps' badges): `src/badge-core.test.ts`, `src/badges.test.ts`, `src/alerts-panel.test.ts`,
# `src/notify-core.test.ts`, `src/notify-settings.test.ts`, `src/chain-time.test.ts`, `src/badge-door.test.ts`,
# `src/hooks-live-badges.test.ts`, `src/hooks-dummy-badges.test.ts`, `src/badges-home.test.ts`,
# `src/badges-wiring.test.ts`; with a fault planted in each part: `node src/badges.faults.mjs`.
# The dock's plugin, from the tree's top (not from `packages`, whose cargo config builds for wasm):
# `cargo test -r --manifest-path packages/user/Cargo.toml --target-dir <dir> -p home-client-plugin`, and with faults
# planted: `node packages/user/Home/client-plugin/chain-time.faults.mjs [--target-dir=<dir>]`.
# On the made-up-data page (`yarn mock`), headless, no node: `node e2e/badges-mock.mjs <chromium|webkit>`,
# `node e2e/notify-mock.mjs <chromium|webkit>`; with faults planted: `node e2e/badges-faults.mjs chromium`,
# `node e2e/notify-faults.mjs chromium` (PLAYWRIGHT_CORE: a folder that holds node_modules/playwright-core).
# A node at its limit on that page: the strip's "Network" switch (off: the dock's host is not connected, and
# nothing comes by itself), or the address `#not-live` (the page starts at such a node).
# In the dock's own page on the keeper's chain (as `e2e/address-reload.mjs` is; the chain must hold an app that
# says a badge, the wallet's is #2795): `[ENGINE=webkit] [VIEW=1280x900|390x844] [HASHED_USER=1]
# [HASHED_ACCOUNT=1] node e2e/badges-node.mjs` (its head says its eleven points, the one table of apps, and what
# it cannot show). RUN ON A CHAIN, points 1 to 10, in Chromium and in Playwright's WebKit, at both sizes. One
# line of point 9 (what waits for an account acted as is counted on its icon) is OPEN under issue 2855: an app's
# queries carry the person's sign-in and not that account's, so its plugin reads nothing of it; the walk prints
# that line with "OPEN (issue 2855)", counts it apart, and is red the day it holds while still marked. With
# HASHED_ACCOUNT=1 point 9 is said as not walked: the page "New shared account" makes no account of such a name.
# On a chain where NO APP SAYS A BADGE the walk can show points 1 to 3 only: `STOP_AFTER_POINT=3` ends it there
# (point 4 is not begun, the last line says "points 1-3 only" and is never the whole walk's); held with no chain
# by `node e2e/badges-node-plan.selftest.mjs [--faults]`.
# POINT 11 WAS NEVER RUN: `AT_LIMIT=1` needs a node with no place for the browser's sockets, `--max-websockets
# <N>` with N other sockets subscribed first (the file's head says why 0 is not that state); the keeper has no
# switch for the option.
# a browser against a chain booted by tools/tokens-demo/demo-chain.sh with the Home package installed;
# from a directory that holds lib.mjs, chain-tool.mjs, home.mjs and node_modules/playwright-core:
PSIBASE_HOST=<name>.lvh.me NODE_EXTRA_CA_CERTS=~/.psibase-dev-ca-lvh/ca.pem PSIBASE=<build>/rust/release/psibase \
CHAIN_DIR=<the chain's directory> SHOP_PLUGIN=<echo_plugin.wasm> VERIFY_WASM=<build>/VerifyMirror.wasm \
VERIFY_SCHEMA=<build>/VerifyMirror-schema.json node home.mjs <port>
# the same with frames' storage kept apart per top-level page (Vault/e2e/partitioned.mjs beside it):
VAULT_PARTITIONED=1 FRAMES_PARTITIONED=1 VAULT_APPROVE=1 … node --import ./partitioned.mjs home.mjs <port>
```
