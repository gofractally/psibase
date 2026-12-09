# Who navigates between apps

A design note. Nothing here is built, and nothing is to be built until the
owner says so. It follows the skill's "Who navigates" (the owner, 2026-12-08):
"in home/iframe approach wallet never navigates only communicates via the home
supervisor... in independent page, supervisor tells wallet (tokens gui, level)
to redirect". Written from the tree at head 807b2ca139.

`A` is the asking app, `O` the owning app, `u` the user. "The host" is the
client host in the supervisor's frame (`Supervisor/ui/src/host`) with the
broker; "the library" is the page side of it in common-lib
(`client-plugin.ts`).

## What happens today

Both trips of the cross-app flow are the pages' own doing. The host has no
message that tells a top-level page to go anywhere.

- **To `O`'s approval page.** The asking page reads the id out of the plugin's
  failure TEXT (`needs-user: tokens <id>: …`), builds
  `https://tokens.<root>/approve.html?request=<id>&user=<account>` itself, and
  calls `window.location.assign`. Bridge: `ui/src/lib/ask.ts` `needOf`,
  `approvalPage`, and `app.tsx` `leave` (on `claude/bridge-page`). Exchange:
  `ui/src/links.js` `approvalPage`.
- **Back.** `O`'s approval page calls its plugin's `decide`, is answered
  `{ back }` from the record, checks that it is on the asking app's site
  (`backAddress`), and calls `window.location.assign`
  (`Tokens/ui/src/approve/main.ts`).

Near it, and not it:

- `host:request-waiting`: a hint to open pages of the asked app. A page must
  not navigate on it.
- `host::present` / `dismiss`: in a browser, `present` for another app's page
  is answered "not shown" and nothing is held.
- The sign-in trip: the library navigates by itself.
- The legacy prompt flow has the right shape, for the old plugins only: the
  prompt page posts "finished" to the supervisor, which sends the person back
  (`common-lib/src/prompts.ts`).

## What the host already knows, without reading anything a page wrote

When `O`'s plugin refuses with `needs-user`, it has just made the host call
`present(route, request, asker)`. That call reaches the host stamped by the
broker with `O` (`call.app`) and with `A`, the app whose view started the chain
(`call.origin`), and it belongs to the page request at the chain's root
(`call.root`). So at the moment the refusal is delivered to `A`'s page the host
holds: which app must ask (the stamp), the request's id (`O`'s plugin's own word
about its own record), which page asked (the channel), and who the user is (the
host's own). It needs nothing from the failure text and nothing from the page.

## The design

### To the owning app's page

1. **The refusal names a hop.** When the host delivers a reply that ends a
   page's request in `needs-user`, and it saw `O`'s `present` on that request's
   chain, the reply carries a field beside the message:

   ```
   { kind: "reply", id, ok: false, source: "plugin", message,
     needsUser: { app: "<O>", hop: "<token>" } }
   ```

   `app` is the broker's stamp. `hop` is an opaque token the host made for this
   page and this request; it is not the request's id and means nothing
   elsewhere. The page shows `O`'s sentence (the message's text, as today) and
   ONE button. The page does not parse the text and does not learn an address.

2. **The person presses; the page asks the host to proceed.**

   ```
   page -> host   { action: "proceed", hop: "<token>" }
   ```

   The host does not redirect by itself: nothing is sent until this arrives,
   and it must come from the page the hop was made for (same channel, same
   origin as the browser gives it), once, within a few minutes.

3. **The host answers with where to go.**

   ```
   host -> page   { kind: "go", to: "https://<O>.<root>/approve.html?request=<id>&user=<u>" }
   ```

   The address is computed by the host:
   - the origin from the STAMPED app name and the network's own root and scheme
     (the host's own origin tells it both);
   - the path is fixed, `/approve.html`: not `O`'s `route`, not anything a
     plugin said;
   - `request` is the id from `O`'s own `present` call, accepted only in the
     form of an id (`[A-Za-z0-9_-]{1,64}`);
   - `user` is the account the host is running as. It is the hint the skill
     describes, and `O`'s page treats it as one.

4. **One handler in the library obeys.** It is the only place a cross-app
   navigation is performed. See "What a forged message can do" below.

### Back to the asking app

1. `O`'s approval page calls its plugin's `decide` (or `decide_standing`), as
   today. The plugin saves the decision in its own table.
2. `O`'s plugin then tells the host that the request is decided and where the
   asker wanted the person back, from the RECORD:

   ```
   plugin -> host   dismiss_to(asker: "<A>", back: "<path>")
   ```

   The host accepts it only on a chain that a page of `O` itself started
   (`call.origin == call.app`), only for a top-level page, and only if `asker`
   is an account's name and `back` is a path: it begins with one `/`, has no
   `//` at the start, no backslash, no control character, and is at most
   `MAX_BACK` long. It then tells that page:

   ```
   host -> page   { kind: "go", to: "https://<A>.<root><back>" }
   ```

   The host builds the origin from the name; the plugin never hands it an
   origin or a whole address.
3. The same library handler obeys. `O`'s page no longer reads `{ back }` or
   navigates; `decide` stops returning an address.

No second press here: the person's press was Approve or Decline.

### How the host knows the return address without trusting a page

From `O`'s plugin's record, not from the host's own memory of who asked. The
host that served `A`'s page is gone by then (the page was left), and what a
host keeps is in the supervisor origin's storage, which is not one store for
every app's page in every browser (see Safari). The record already holds the
asker as the broker stamped it when the request was made, and the path, which
the wallet checked then. The host trusts `O`'s plugin for those two values and
constrains what they can become: an app's own origin on this network, and a
path. The worst a wrong or hostile `O` plugin can do is send the person, from
`O`'s own page, to a page of some app of this network: what a link on `O`'s
page could do.

### What a forged "go" can do: nothing

The library takes a `go` only as it takes every message of the host today: the
event's source is the supervisor frame the library itself created, and its
origin is the supervisor's (`client-plugin.ts`, the `event.source` and
`event.origin` tests). Another window, a frame of another origin, or a script
of another site cannot produce that pair. Beside that, the handler:

- takes a `go` only while one is expected: after its own `proceed`, or (on the
  owning side) after a `decide` call it made is answered; an unasked `go` is
  dropped;
- accepts only an `https` address (the network's scheme) whose host is an app's
  host of this network, the same test the host's `ofThisNetwork` makes;
- then calls `window.location.assign`.

The supervisor frame cannot navigate the top-level page itself: a cross-origin
frame may do that only with a press inside it, and the frame shows nothing. So
the page side has to perform the navigation, and the handler is that place.

What this does NOT do: stop a page from navigating by its own script. A
top-level page can always set its own location. The rule that a page never
builds a cross-app address is kept by there being no reason to (the library
does it) and by a test that reads every UI's source for a hand-built
`approve.html` address or an `assign` to another app's host. What the design
guarantees is on the other side: `O`'s page shows only the record, and the
return address comes only from the record.

### Under home

The same two host messages, addressed differently. A framed app's page is not
top-level, so the library's handler does not navigate: it has nothing to obey.
Instead the host tells HOME:

- on `proceed`: home is told `{ app: O, request: <id>, for: A }` and shows `O`'s
  frame on top of `A`'s, with the request;
- on `dismiss_to`: home is told the request is decided, takes `O`'s frame away,
  and `A`'s page is told to ask again.

No page navigates and no address is built. How home and the host speak is the
dock's design (gofractally/psibase#2444) and is not settled here; what this
note fixes is that the page-facing contract is the same in both: a refusal with
`needsUser`, a button, `proceed`.

## Safari

On Safari the supervisor origin's IndexedDB is kept per top-level origin
(gofractally/psibase#2376). For an app on a host of its own that breaks the
trip at `O`, before any navigation question: the request `O`'s plugin recorded
while it ran under `A`'s page is not in the store `O`'s plugin sees under `O`'s
own page, so the approval page finds no request. The two messages of this note
need no shared storage (each is computed from a live chain of calls on its own
side), but the record they point at does. This design does not fix that and
does not depend on it being fixed: it fails closed, as today. Under home there
is one top-level page and one store, which is why the dock is the path that
should work there; that is to be confirmed on Safari itself.

## The call sites to switch

| Where | Today | After |
|---|---|---|
| Bridge page, `ui/src/app.tsx` and `ui/src/lib/ask.ts` (`needOf`, `approvalPage`, `leave`) | parses the id from the text, builds the address, `location.assign` | shows the sentence and the button; the button calls the library's `proceed(needsUser)` |
| Bridge page, framed: `askHost` posting to its parent | a message of the page's own to whatever frames it | nothing of its own: the same `proceed`; the host tells home |
| Exchange, `ui/src/links.js` `approvalPage` and its caller | the same parsing and address | the same `proceed` |
| Wallet, `ui/src/approve/main.ts` (after `decide`) | reads `{ back }`, checks it, `location.assign` | nothing: the plugin's `dismiss_to` and the library's handler |
| Wallet plugin, `decide` / `decide_standing` | answers `{ back }` | calls `dismiss_to(asker, back)`; answers nothing to navigate on |

## Tests

- Host: a `needs-user` after `O`'s `present` carries `needsUser` with the
  stamped app; one without a `present` does not; `proceed` from another
  channel, a second time, or after it ran out is refused; the address is built
  from the stamp and a fixed path whatever `route` said; an id not in the form
  of an id is refused.
- Host: `dismiss_to` from a chain another app's page started, from a view, with
  a name that is no account's, with `//evil`, a backslash, a scheme, or too
  long a path: each refused, nothing sent.
- Library: a `go` from a window that is not the supervisor frame, from another
  origin, unasked, or to an address that is not an app's host of this network
  is not followed; a framed page does not navigate.
- Source rule: no UI builds an `approve.html` address or assigns to another
  app's host.
- Browser walk (`client-host.mjs`, APPROVE): the shop's page presses, is sent,
  the wallet's page approves, and the shop's page is back at the recorded path,
  with the pages' own navigation code gone.

## Open

1. Whether the button's sentence stays the plugin's text or becomes the host's
   own wording around the stamped app's name (the name is the host's word; the
   text is the plugin's).
2. How home and the host speak (the dock's design).
3. The Safari record, which belongs with gofractally/psibase#2376.
