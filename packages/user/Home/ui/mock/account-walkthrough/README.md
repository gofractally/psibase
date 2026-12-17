# Account walk-through (mock)

**Mock — proposed model, nothing here is on a chain.** A static folder that opens from disk: the Home dock and its
apps as a person would see them, for five account flows (and one side road), with what each step would send and change
behind "Details". Dummy data, no back end, no server.

The flows: 1 create · 1b the Accounts app (the path `psinet / Accounts`, then on the app's own page the account's name,
an About block and the tabs Profile · Security · Authority) · 2 appoint a manager · 3 the manager deploys from Files ·
3b "List your app" in the App Store · 4 hand over · 4b the market as escrow · 5 control and recovery · 5b a team deploys.

## Rebuild (one command, milliseconds)

    PATH=/opt/homebrew/opt/node@22/bin:$PATH node build.mjs [out-dir]      # default ./dist; then open dist/index.html

No bundler, no installs. `build.mjs` copies the product's real style sheets in unchanged, in reading order
(`AuthSig/ui/site/{base,shared,page}.css`, `Home/ui/src/{dock,roles}.css`) as `assets/product.css`, plus one generated
rule so the mock's Dark / Auto / Light switch can hold a scheme the device does not, then the four files of `src/`.
Also copied: the App Store's own `store.css` (its icon shape and banner), and from the sibling mock
`../key-type-cards` its hooks (`assets/key-hooks.js`) and the cards' part of its sheet: a person's Security tab IS that
mock's section (the full one, with each card's Details and the "pretend all are built" switch, is
`../key-type-cards/index.html` beside this folder).

The walk (headless Chromium over `file://`, both sizes, writes the pictures):

    node walk.mjs [built-dir] [shots-dir]        # defaults ./dist ./shots
    PLANT=setManager node walk.mjs               # planted faults, each red: flow 2
    PLANT=approve node walk.mjs                  #   flow 5b (a team member's approval does nothing)
    PLANT=listApp node walk.mjs                  #   flow 3b (the App Store's "List it" sends nothing)

## What is where

| file | what |
| --- | --- |
| `src/hooks.js` | `AccountHooks`: the ONE module that reads and sends. An in-memory picture of the proposed tables; each send records the proposed transaction and the rows it changed. |
| `src/flows.js` | The steps: a prepared state (built through the same hooks), what to press, how the mock knows it was pressed; each flow's end state (`goal`). |
| `src/ui.js` | The screens (inside `#device`) and the mock's own strip (`mk-…`). Screens call only `AccountHooks`. |
| `src/mock.css` | `mk-…` the strip; `ax-…` what the proposed account screens add to the real sheets; `fl-…` Files, drawn by hand. |

## The hook interface

Every send answers `{ ok: true, tx }` or `{ ok: false, why }`; `why` is a sentence a person can read, and the screens
show it as it is. `tx = { no, title, signer, payer, key, actions[], notes[], changes[{ table, key, before, after }] }`.

```
AccountHooks {
  create(as, name)                                   as → accounts::newAccount(name)
  setManager(as, account, manager)                   as → accounts::actAsOwner(account, [ account → auth-delg::setManager(manager) ])
  upload(as, account, folder)                        as → files::upload(account/folder/…)            (as's own sends)
  deploy(as, account, folder, code, site)            as → auth-delg::actAs(account, [ account → files::deploy(folder, code, site) ])
                                                     a team member whose weight alone is under the threshold:
                                                     as → auth-multi::propose(account, [ … ]) and the answer has `waiting`
  offerOwnership(as, account, to, { dropRecovery })  [as → accounts::actAsOwner(account, [ account → accounts::setRecovery(to) ]),] as → nft::credit(id, to)
  acceptOwnership(as, account)                       as → nft::debit(id)
  takeBack(as, account)                              as → nft::uncredit(id) [+ setRecovery back]
  setControl(as, account, control)                   as → accounts::actAsOwner(account, [ account → accounts::setAuthServ(svc), account → svc::set…(…) ])
        control = { kind: "one", manager } | { kind: "team", members[], threshold } | { kind: "owner" }
        member  = { account, weight } | { key, label, fingerprint, weight }       weight ≥ 1; threshold ≤ the weights' total
  approve(as, proposalId)                            as → auth-multi::approve(account, id)   the approval that reaches the threshold runs it
  setRecovery(as, account, contact)                  as → accounts::actAsOwner(account, [ account → accounts::setRecovery(contact) ])
  startRecovery(as, account, newOwner)               as → accounts::startRecovery(account, newOwner)     sets pendingRecovery
  cancelRecovery(as, account)                        owner → accounts::cancelRecovery(account)
  finishRecovery(as, account)                        anyone → accounts::finishRecovery(account)          after 7 days: moves the nft
  listOnMarket(as, account, price)                   as → nft::credit(id, market) + as → market::list(id, price)   (one transaction)
  cancelListing(as, account)                         as → market::cancel(id)       only the listing owner; the token returns
  buy(as, account)                                   as → tokens::credit(market, price) + as → market::buy(id) + as → nft::debit(id)
  setProfile(as, account, { displayName, line })     as → <rule>::actAs(account, [ account → profiles::setProfile(…) ])   (own account: direct)
  listApp(as, account, folder, category)             ONE transaction, three inner actions: see "List your app" below
  // reads
  exists(name) account(name) standing(person, account) owned(person) managed(person)
  offersFor(person) resetsFor(person) listings() proposals(account) proposalsFor(person)
  profile(name) mayManage(person, name) about(name) listingOf(account, folder) requirements(listing, category)
  cleanKey(text) fingerprintOf(text) state() last() log() reset()
}
```

Proposed tables, as Details draws them: `accounts { account, ownerToken, authService, recovery, pendingRecovery }`,
`nft { id, holder, pendingTo }`, `auth-delg { account, manager }`, `auth-multi { account, members[ { account | key, weight } ], threshold }`, `proposals { id, account, by, does, approved[] }`,
`files { path, root }`, `setcode { account, codeHash }`, `market { nft, listingOwner, price }`,
`profiles { account, displayName, line }`, `app-store { account, name, line, category, path }`.

Rules the dummy implementation holds (the walk checks them): the token's holder is the only owner; only the owner may
change control, recovery, or hand over; an offer or a listing suspends the former holder's owner powers; a reset only
sets `pendingRecovery` and moves nothing for 7 days; the manager is untouched by every change of owner.

## What the mock assumes of Files' deploy (flow 3) — for whoever builds the real thing

- **Where it is pressed:** in Files, in the folder of the account in use (`bob-2026 as shop-2026` → `shop-2026/`), a
  **Deploy** button on an uploaded folder. It is the page's one primary action once a folder is there.
- **Inputs (three):**
  1. `folder`: the path of the uploaded folder, `shop-2026/shop-site`;
  2. `code`: which file in it is the service code: `service.wasm` (the mock takes the one `.wasm` at the folder's top);
  3. `site`: which subfolder is the website: `site/` (the mock takes the subfolder named `site`).
  The mock does not ask the person for 2 and 3; it shows what it found ("It holds an app (service.wasm) and a website
  (site/)"). A folder with neither, or with two `.wasm`, is not drawn.
- **Upload first, separately:** the files are already stored under `shop-2026/shop-site/` by the manager's OWN sends
  (`bob-2026 → files::upload(…)`, no approval sheet). Deploy uploads nothing.
- **ONE transaction:** `bob-2026 → auth-delg::actAs(shop-2026, [ shop-2026 → files::deploy(shop-2026/shop-site, code: service.wasm, site: site/) ])`.
  `files::deploy`, running as the account, sets the account's code (`setcode { account, codeHash }`) AND points the
  account's website at the `site/` subfolder's root (`files { path: "shop-2026/ (site)", root }`): both or neither.
- **Before it is sent:** Home approves nothing. The service that owns programs (`setcode`; called **Programs** here)
  asks its own question on its own page, in a window of Home's whose title bar says who asks ("Programs asks",
  "bob-2026 as shop-2026 · through Files"): "Allow Files to replace the program shop-2026 runs?", what will change,
  four client-side checks in words, "Always allow Files to do this for shop-2026" (off), **Allow** / **Don't allow**.
  Then, just before signing, Home enforces the passkey freshness (below). In this mock a deploy from Files ALWAYS
  carries the program, so Programs always asks; an update of pages only is played in the store (flow 3b, step 3b.9).
- **What "Deployed" shows:** a green note in the folder: "Deployed — Live at shop-2026.psinet.example — the app from
  service.wasm, the website from site/", with **Open** (the site at that address). The button becomes "Deploy again".
  The account's page gains a card "It is live" with the same address.
- **Refusals in words:** not a manager ("You do not manage shop-2026, so you cannot deploy to it."); folder not
  uploaded; a program that fails a check. A member of a team whose weight alone is not enough is NOT refused:
  Programs' page says "it waits for the team, and yours is the first approval", and the one transaction is
  `auth-multi::propose(account, [ files::deploy(…) ])`; Files then shows "Waiting for 1 more approval" and who can.

## What the mock assumes of the App Store's "List your app" (flow 3b)

- **Where:** a quiet line at the foot of the store's first page ("Made an app? List your app"), not in a shopper's way.
- **Choose:** the account (those the person owns or manages; the only one is chosen for them) and a folder of that
  account's files. A folder the store can read a listing from is marked "Looks like an app"; others cannot be chosen.
- **What the store reads from the folder:** the program (`service.wasm`), the pages (`site/`), and `listing/`: icon,
  description (`about.md`), terms (`terms.md`), screenshots; name and one line. The CATEGORY is not in the folder: it
  is chosen in the preview (this is the one requirement that fails first, so the fixing is seen).
- **Preview:** the card and the page as shoppers will see them, beside nine requirements, each passed or failed in
  words; a failed one says how to put it right. "List it" is disabled until all pass; the store's hook refuses too.
- **ONE transaction, issued from the App Store's side:**
  `bob-2026 → auth-delg::actAs(shop-2026, [ shop-2026 → setcode::authCode(shop-2026, <sha-256 of service.wasm>, 0, 0), shop-2026 → ipfs::deploy("shop-site", [service.wasm], site: true), shop-2026 → app-store::list("/site", "Shop", "…", "Shopping") ])`.
  State: the `setcode` row, the `files` site row, the `app-store` row.
- **Who asks what** (owner: "Home is not the one that can approve setcode and is entirely a router to other apps
  that know what is up"):
  1. **Programs' own question** (setcode's client plugin), on its own page in a window of Home's: "Allow App Store to
     replace the program shop-2026 runs?"; what will change ("shop-2026 runs no program yet" / "It replaces the
     program shop-2026 runs now"); the checks it made on this device before anything is sent ("It is a valid
     program", "It only uses what the network allows", "Size 212 KB — within the limit", "It matches the file in
     shop-site", the fingerprint behind Details); "Always allow App Store to do this for shop-2026" (off by default);
     **Allow** (the one primary) and **Don't allow** (nothing is sent, and the store says so). A failing check ("It
     uses something the network does not allow") disables Allow and says what to do.
  2. **Passkey freshness, enforced by Home just before signing.** Each plugin that adds an action declares
     `freshness: T` with it (no separate call): T > 0 = seconds since the passkey was last used; 0 = confirm with the
     passkey now; -1 = no requirement. The mock's values: `setcode::authCode` 60, `ipfs::deploy` / `files::deploy`
     3600, `app-store::list` -1. Nothing is asked while the transaction is put together. Just before signing Home
     takes the strictest (the minimum of those ≥ 0) and, only if the passkey was used longer ago, shows its one small
     step "Confirm it's you" ("App Store asks, to list shop-2026 in the App Store."): once for the whole transaction.
     The strip's "Passkey last used" (just now / 2 min / 10 min / yesterday) makes the result change; Details shows
     the table "Freshness asked" and "Enforced: min = 60 s · passkey last used 2 min ago → asked".
  3. **Files and the App Store ask nothing of their own here**: making the folder the site and listing it are the
     manager's ordinary acts in the app whose button was pressed. A DECISION TO CONFIRM.
  Order on screen: List it → Programs' question (Allow) → [Home's passkey step, only if stale] → Listed.
- **Listed:** the store's page of the app, "Open", and "Update listing" (opens the preview again; with nothing
  changed it says so and sends nothing). An update of the listing only (step 3b.9: another category) carries no
  `setcode::authCode` line: Programs asks nothing, the strictest freshness is Files' 3600 s, and ten minutes after
  the passkey nobody asks anything. Details says "consent: none asked".
- Details of the transaction: the lines as before, plus "consent: setcode's client plugin, remembered: no/yes" and
  which layer showed its page.
- bob is NOT in the role when he does this: he chose the account inside the store, and the bar still says bob-2026.

## What is faked

- The folder chooser: "Upload folder" always picks the same `shop-site/` (5 files). No real files, sizes or hashes.
- The passkey: a stand-in sheet, where the device's own prompt would be. How long ago it was used is chosen in the
  mock's strip ("Passkey last used"); using it sets "just now".
- The program's checks: always the same four; "The program: fails a check" in the strip makes one fail. Nothing is
  read or validated. "Always allow" is kept in memory until the next step is picked.
- "You are: alice / bob / carol" in the mock's strip stands for signing in as that person. Where the walk's next step
  is that person's, the switch opens the screen that step starts on (carol "arrives from the market's list").
- The market is three screens (what listing means, listed, bought); there is no list of listings, no bids, no payment.
- Time: the 7 days are never waited; `finishRecovery` exists in the hooks and in Details' notes, not on a screen.
- The App Store is drawn by hand (`as-…`) after the real one's classes (its React and Tailwind page cannot be used
  without a bundler); its other apps are a made-up shelf. Screenshots in the listing are drawn boxes.
- The About block's numbers and dates are dummy ("12 Mar 2026", "42 things signed" plus what the walk sent);
  "Frozen by the network" is not drawn. Who made an account is kept OUTSIDE the mock's tables, because no table
  holds it today (Details says where each fact comes from).
- Profile: name and one line only; no picture chooser. A person's Authority tab is one card of words.
- The key-type cards on a person's Security tab are the sibling mock's hooks and styles with the first set of names;
  the cards' own Details and the switches are only in that mock.
- Wallet, Chat, Settings, Sign out, fuel, "Log in to another account", "New folder", `local/`: drawn, inert.
- A team's approval is played once (flow 5b: bob proposes a deploy, "Waiting for 1 more approval", carol approves on
  Home, it runs). A KEY that is a member is drawn and counted but cannot approve here: nobody signs in as a key.
  Rejecting or withdrawing a proposal, and a proposal's expiry, are not drawn.
- A pasted key is never checked: anything non-empty is taken, cleaned of spaces, line breaks and PEM header lines,
  and shown by the name the person gives it ("Key 1" until named), its made-up fingerprint behind Details.

## Questions this mock raises

Things that had to be decided to make the screens coherent, or that would not come out coherent:

1. **Who pays for storage when a manager uploads as a role?** The mock has bob upload with his own sends into
   `shop-2026/`, and count the storage to shop-2026's quota. So Files must let an account's manager write under the
   account's folder without acting as it — who is charged, and who gets the credit when it is deleted later?
2. **What travels on a hand-over?** The mock: the manager stays and keeps working; the recovery contact stays unless
   the giver removes themself (default ON: "Remove alice-2026 as recovery contact"), because a kept recovery contact
   could take the account back after 7 days. Removing sets the RECEIVER as recovery contact in the same transaction
   as the offer (so there is never none), and taking the offer back restores it. Should that instead happen at
   accept time, inside the accounts service?
3. **A recovery contact who is also the owner** (the default for a new account: alice is all three) protects nothing.
   Should Home nag until a different one is chosen?
4. **The market's code can do anything an owner can while it holds the token — what must a market promise or be
   limited to?** (The owner's ruling: the market "owns" the account while listed, an advanced escrow agent; it
   records the listing owner, who alone may cancel and may list again.)
5. **Recovery while listed or offered.** The mock refuses to START a reset while the market holds the token. A reset
   already under way when the account is listed, offered or sold: does it follow the token to the buyer (who then
   loses the account 7 days later) or is it cancelled by any change of holder? The mock does not show it.
6. **A bought account keeps the seller's recovery contact.** The buyer's first screen names it and offers to change
   it, but until the buyer does, the seller's contact can start a reset. Should a sale clear it?
7. **Acceptance.** A person only gets an account by accepting (`nft::debit`); a receiver who has never accepted
   account tokens sees the offer first, never the account. Does a person who has set the token service to
   auto-accept get accounts pushed on them — and the bills that come with being the fallback payer?
8. **Network accounts** (root, producers, the system services) need a stated holder of their ownership token, or a
   stated exception.
9. **A person's own account**: who holds alice-2026's own token? Herself (a circle), nobody (then no hand-over and no
   recovery by this route), or her passkey's account? The mock keeps people out of the tables.
10. **"Only the owner"** is drawn as a third account rule (`auth-owner`: "whoever holds the token"). Or is it
    `auth-delg` with the manager field empty? With a fixed name in it, it would go stale on hand-over.
11. **The owner acting when not the manager**: the mock sends `accounts::actAsOwner(account, [ … ])` for everything
    an owner does, including a deploy. Is `actAsOwner` unlimited (any action as the account), and does the bar then
    say "carol-2026 as shop-2026 · Owner"?
12. **Weights are a service change.** Today's auth-multi accepts an account OR a key as a member, with LEVELS
    (View / Propose / Approve) and an approvals COUNT; what it lacks is weights. The team editor here (the owner's words: "people or keys with
    advanced mode offering to set weights and a threshold") needs `members[{ account | key, weight }]` and a
    `threshold`. **How do levels and weights combine?** Is a View member weight 0? May a Propose-only member's
    proposal count as an approval (here proposing counts as the proposer's own approval, at their weight)?
13a. **A key as a member**: how does its holder see what waits and approve it, with no account to sign in to Home
    with (a link? the terminal?). Who pays for the approval's transaction? The mock draws the key but cannot play it.
13b. **Where a waiting proposal is seen**: the proposer sees it in Files ("Waiting for 1 more approval"); the others
    on Home's own page as a card. Today that belongs to the shared account's page (MultiAuth's "Waiting" tab). Both?
13c. **The simple view when weights are in use** says so and hides the N-of-M stepper. Should it instead offer
    "Reset to equal weights"?
13. **The role row vs. the account's page.** The real menu's row enters the role; the mock adds a second section,
    "Accounts you own", whose rows open the account's page, and in a role the row "How shop-2026 is controlled".
    Should it be one row with two targets?
14. **Profile ?** (the owner asked it as a question: "psinet / Accounts / username / Profile ?"). Drawn as the first
    tab of the account's page in Accounts. Or is Profile its own app (Profiles, as today), with only a link here?
    If a tab: who may change an account's profile — the mock says whoever manages it.
14a. **The path** is drawn as the owner said it: the bar says `psinet / Accounts` and nothing more; the account's
    name and Security | Authority are on the app's own page. So today's "Sign-in & security" (AuthSig) and "Shared
    account" (MultiAuth) pages become what Accounts shows under Security and Authority — framed, or rebuilt?
14b. **Which tab opens first?** The list opens Profile; the menu's "Accounts you own" and the role's row open
    Authority. For a person the owner named Security first.
17. **Files "Deploy" and App Store "List your app": two doors to the same deploy?** Or is Files' button only "Update"
    (pages and program of something already listed), and the first deploy always the store's?
18. **May the App Store's plugin ask Files' plugin to deploy without Files' own permission prompt?** The mock shows
    ONE sheet of Home's naming three apps; today each plugin's call to another may prompt on its own.
19. **Un-listing and taking the app down** are two things (the listing row, and the program and site). Which does
    "Remove from the App Store" do, and who may: the manager, or only the owner?
20. **Choosing the account inside the store** (flow 3b) acts as shop-2026 without the person entering the role: the
    bar still says bob-2026 while the sheet says "bob-2026 as shop-2026". Should the store instead ask Home to enter
    the role first, so the bar says so?
21. **Should the accounts row record the creator or inviter, and the creation time?** Neither is recorded today.
    Under this model the creator is the first owner, manager and recovery contact anyway; the inviter is only in
    invite's gift record `{ id, inviter, account, fromHost }`, with no lookup by account.
22. **Is the inviter public?** The About block shows "Invited by @dana-2026" to anybody who opens the page.
23. **"Activity" and "last changed"** come from counters (`txSequence`, `authSequence`): the chain can say how many,
    not when. "2 days ago" needs a time recorded, or an event index.
15. **The level chip in the bar** says "Manager" or "Owner" here; the real chip says View / Propose / Approve.
16. **Who pays for what the account does** after a hand-over: the New account page says "Owned by @alice. You pay for
    what it does." Does the payer follow the token?
24. **What is the program app called?** The `setcode` service needs a plain name for the title bar of its question.
    The mock says **"Programs"** ("Programs asks"); the other candidate is **"Installer"**. ("System" says too little.)
25. **Where is "Always allow App Store to do this for shop-2026" kept, and how is it taken back?** The mock keeps it
    on the device, with the program app's client side. Suggested: listed in the Permissions page, per app and per
    account, with "Stop allowing". If it is kept on the chain instead, it follows the person to other devices.
26. **Does a remembered allow survive a hand-over of ownership?** Suggested: NO. It belongs to the person who gave
    it, for that account; a new owner or a new manager starts with none.
27. **Who validates when the terminal (clpsi) deploys?** The checks are the client side's. Does clpsi run the same
    checks before it sends, and does the service refuse the same things on the chain, so that a client that skips
    them gains nothing?
28. **The value of T for each action.** The mock uses setcode 60 s, Files' deploy 3600 s, App Store's list -1. Who
    sets them (the app, the network, the person in Settings), and may a person make them stricter?
29. **A pages-only update asks nothing at all** in the mock (no program question; freshness 3600 s). bob acts as
    shop-2026 there and no service showed a page of its own: should Home's "Sending as shop-2026" sheet show then?
30. **A deploy from Files always carries the program** in the mock, so Programs always asks. Should Files leave the
    program line out when the file has not changed, as the store's update does?
31. **A team's proposal** (flow 5b): the proposer answers Programs' question; do those who approve later see the
    same page and the same checks before their approval?
