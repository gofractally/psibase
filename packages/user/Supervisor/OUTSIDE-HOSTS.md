# Outside hosts: an app reaches another network only through the user's list

gofractally/psibase#2456. The first two sections are the CONTRACT (fixed; the relay's
carrier builds on it). The rest is where it lives, what was checked, and what is open.

## The call

```rust
// rust/psibase_client_plugin/src/host.rs, trait Api = "host"; use host::outside(host, request)
fn outside(host: String, request: OutsideRequest) -> OutsideResponse;

pub struct OutsideRequest {
    pub method: String,        // "GET" or "POST"
    pub path: String,          // begins with "/", query included; no fragment; printable ASCII
    pub content_type: String,  // of the body; empty with no body. The only header a plugin says
    pub body: Vec<u8>,         // empty for a GET; at most 1 MiB
}
pub struct OutsideResponse {
    pub status: u16,           // ANY status the outside host gives is an answer
    pub content_type: String,
    pub body: Vec<u8>,         // at most 1 MiB (host::OUTSIDE_CAP); more is a failure, not a cut
}
```

- `host`: a DNS name of two labels or more, lower case, optionally `:port`
  (`provider.example`, `provider.example:8443`). No IP literal, no user, no wildcard.
  The request is `https://<host><path>` and nothing else.
- The request carries no cookie, no `Authorization`, no session and no header of this
  network, and no referrer. A redirect is not followed (it is a failure). 20 seconds
  for the whole exchange.
- Failures are values with a kind (`psibase_client_plugin::kind`):
  - `not-allowed`: the host is not on the user's list. The text names the page's app,
    the plugin's app and the host.
  - `host`: no page asked; not a named https host or not a request; redirected; over
    the cap; timed out; unreachable (in a browser also: the outside host does not let
    this network's origin read its answer).
  - `not-signed-in`: nobody is signed in.
- The answer is UNTRUSTED data: the outside host's word.
- In a browser the outside host must grant CORS (`Access-Control-Allow-Origin` for
  `https://supervisor.<network>` or `*`; a POST with a content type other than
  `text/plain` is preflighted). A psibase node's relay and merkle query hosts answer
  `*`. A terminal has no such condition.
- **The outside host learns which network the user came from**: a browser sends
  `Origin: https://supervisor.<network>`, which cannot be withheld, beside what a
  browser says of itself to every host (`User-Agent`, `Accept-Language`, the `Sec-`
  headers). A terminal sends `Accept` and `Host` and nothing else of its own.

## The rule every host keeps

1. **Only inside a call a page (a view) started.** The host knows which page's call is
   at the root of the chain a host call belongs to (`pageThatAsked` in the browser,
   `whose(root)` in clpsi). A subscription's update, a timer and an event have none:
   refused.
2. **The user's list, by the triple (page's app, plugin's app, host), matched
   exactly.** The page's app is what the user is in; the plugin's app is the broker's
   word for who makes the host call. Equal: "Bridge may contact H". Different (bridge's
   page called relay's plugin): "Bridge, through Relay, may contact H". An allowance
   for bridge's own plugin is not one for relay's plugin under bridge's page, nor for
   bridge's plugin under another app's page. No subdomain, no parent domain, and
   another port is another host.
3. **Not on the list.** clpsi asks, in its own words at the terminal whose view asked:
   "Allow bridge, through relay, to contact H?", "It can send that host anything it
   knows about you here.", choices "Allow, and remember" / "Not now". Yes is written to
   the list and the request is made; anything else is `not-allowed` and nothing is
   remembered. A script (`clpsi call`, with `--yes` or without) is not asked:
   `not-allowed`. **The browser host refuses with `not-allowed`**: it has no surface of
   its own to ask on (`ask` is answered "this client cannot ask that question yet") and
   never asks through an app's page. The supervisor-drawn question and the list's
   screen are one piece of shared UI, not built.
4. No plugin and no page of an app can write the list: there is no host call for it,
   and the one message that reaches it is taken from the dock's top page only (below,
   "The dock's four actions").

## Where the policy is, and why the request has a page of its own

`packages/user/Supervisor/site-settings/` holds the policies, as files of the site in Files:
`_csp-paths` one for an exact path, `_csp` for everything else (written `*` below). The shared worker's script
(`/assets/worker-<hash>.js`) is under `*`, like `sign-in.html` and `prompt.html`;
`/index.html` (the legacy supervisor) has its own.

**`https:` is in `connect-src` of ONE page: `/outside.html`.** Its whole policy:
`default-src 'none'; script-src 'self'; connect-src https:; frame-ancestors {{root}}
*.{{root}}; base-uri 'none'; form-action 'none'; object-src 'none'`. (Its ancestors are
`/host.html` AND the app's page above that, so `frame-ancestors` has to name the
network, as `/host.html`'s does; a page that frames it directly gets nothing from it:
see below.) `/host.html` gained only
`frame-src … supervisor.{{root}}/outside.html`. `*`, `/index.html` and every other
page are as they were, and `/host.html` still cannot connect outside the network.

This is narrower than "`https:` on `/host.html`", which was the plan, because of what
`/host.html` also runs: when a client plugin's transaction is signed it loads the
LEGACY supervisor (`host-entry.ts` → `legacy-start.ts`), which transpiles and runs the
legacy plugins a signature needs (`transact`'s, and the ones it calls), and gives
privileged ones a synchronous request to any address the page's policy allows
(`plugin/plugin-host.ts`, `sendRequest`). With `https:` on `/host.html` the policy
would have stopped being what confines that.

The path of a request: host (in the SharedWorker, or in the frame) checks rules 1 to 3
→ the `/host.html` frame of the page that asked (`remote.ts`, message `outside`; never
another frame) → its one hidden child `/outside.html` (`host/outside-client.ts`), on
a port the child made → `fetch` with `credentials: "omit"`, `redirect: "manual"`,
`referrerPolicy: "no-referrer"`, `cache: "no-store"` (`host/outside.ts`).

**The two frames speak over a port of the child's making.** As its script first runs,
`/outside.html` makes a `MessageChannel` and hands one end to its parent's window, for
its own origin, in the one window message it ever posts (`host/outside.ts`,
`serveOutside`). `/host.html` takes a port only from its own child frame, of its own
origin (`host/outside-client.ts`), and that is the one message whose source it looks
at. Every request and every answer after that is on the port. Not from window to
window, because an engine was seen to get that wrong (Playwright's WebKit 27.2): a
`postMessage` to a window of the same origin, called in tail position of strict code
from a promise reaction or a timer, arrived with the RECEIVING window itself as its
source. The child answered exactly so, its parent dropped the answer by its check of
the source, and the plugin was told "did not answer in time". A message on a port has
no source to be wrong about, and the child's one window message is a statement of its
script's first run, where the source was seen to be right.

**`/outside.html` trusts nobody's word that a host is allowed**: it reads the user's
list itself and refuses what is not on it (`outsideIfAllowed`). It answers only its
parent, only a parent of its own origin: its port is handed to that window and to no
other, and where it is not framed to nobody.

### The trust, as it now is

`/outside.html` can connect to any `https://` host and to nothing else new, and the
only code that runs there is the supervisor's own: the check of the user's list and
the request (its own entry, which is one call, the chunk `outside-page`, and the
build's 6 KB `page-shared`; no plugin, no broker, no legacy supervisor, no key store,
no wasm, no worker, no frame, no script of another origin; checked on the built
package). To every outside host the browser adds `Origin` (the network the user came
from), `User-Agent`, `Accept-Language` and its `Sec-` headers; nothing of this network
is added by us.

If the supervisor's own files were replaced (by whoever controls the `supervisor`
account), a script there could send to any https host whatever a script of the
supervisor's origin can read. That is the data a compromised supervisor could already
send to a host of this network: the page adds a direct way out, not new data. Nothing
an app serves runs in it.

## What `https:` opens and what it does not

`fetch`/XHR/`sendBeacon`/EventSource to any `https://` host and port, from that page
only. Not `http:`, `ws:`, `wss:`; nothing for frames, scripts, images, forms or
navigation.

## Where the list is kept

- **Browser:** IndexedDB of the supervisor's origin, database
  `psibase-client-host-outside`, key `[chain id, user, app, via, host]`, value
  `{ at }` (`host/outside-store.ts`). No credential. Removed by `clearHostState` with
  everything else the host keeps (one app's rows where one app is cleared).
- **Browser, what the person REFUSED:** the same database and the same object store.
  A line is ALLOWED or REFUSED and never both. An allowance is the row above; a
  refusal (the dock's "Don't allow") is the row with the same five members and a
  sixth, the word `refused`: `[chain id, user, app, via, host, "refused"]`, value
  `{ at }`. The network and the account are in a refusal's key where they are in an
  allowance's, and so are the app and the plugin's app: one person's refusal is not
  another's in the same browser, and one app's is no other app's. Writing a line
  either way takes the row of the other kind away in the same transaction; taking a
  line away takes both. **A refusal allows nothing and the host decides nothing by
  it:** a request is let through by a read of the five-member key exactly (`has`),
  which cannot find a six-member row, so a refused host is answered `not-allowed` in
  the words of a host with no line. It is kept for the dock, which reads it and does
  not put its question again. Like an allowance it is this device's and this
  browser's: it does not travel with the account, and writing it or taking it back
  is no transaction. NOTHING of the list, allowed or refused, is in the account's
  settings.
- **clpsi:** `<home>/<chain id>/<user>/outside.json` (0600), the allowed rows
  (`rust/clpsi/src/outside.rs`). It keeps no refusal: "Not now" is remembered
  nowhere (rule 3).
- **Safari:** storage of the framed supervisor is per top-level site (`storage-keys.ts`,
  #2376). A row is read under the page of the app it is for, which is where it is
  used; a screen on another site does not see it. Not found is never allowed. One
  place for every page needs the node's `hostdb`, which is not on head.

## For the settings screen (not built), and for a developer or a test now

```ts
// packages/user/Supervisor/ui/src/host/outside-store.ts
type Line = { app: string; via: string; host: string; at: number; refused?: true };   // via === app: the app's own plugin
has(chain, user, app, via, host): Promise<boolean>                       // there AND allowed: what a request is let through by
list(chain, user): Promise<Line[]>                                       // allowed and refused, by app, then via, then host
set(chain, user, app, via, host, allowed: boolean): Promise<void>        // write one allowed, or take one away (allowed or refused); refuses what is not an app or a host
refuse(chain, user, app, via, host): Promise<void>                       // write one refused (an allowance of it goes)
```

The screen shows `allowanceText(app, via, host)`: "bridge may contact H" /
"bridge, through relay, may contact H", and before adding one, `ALLOWING_MEANS`: "It
can send that host anything it knows about you here. The outside host learns which
network you came from (the Origin header)."

The list has two writers in a browser, and one in a terminal:

- **Browser, the dock:** the four actions below, from the dock's top page.
- **Browser, a developer or a test:** `outsideHosts.list(user)`,
  `outsideHosts.set(user, app, via, host, allowed)` and
  `outsideHosts.refuse(user, app, via, host)` in the `/host.html` frame (the
  console with that frame chosen; a test's script evaluated in it). A page of an app is
  another origin and cannot reach the object; a plugin is a wasm module with no
  objects; no host call leads to it.
- **clpsi:** `clpsi outside` (the list), `clpsi outside allow <app> <host> [--via
  <app>]`, `clpsi outside remove …`.

## The dock's four actions

`ui/src/host/outside-dock.ts`, answered by the `/host.html` frame the dock holds
(`host/frame.ts`). The dock's top page (`home.<network>`) reads and changes the list
for ONE app a channel: messages on the channel `dock/<app>`, in the envelope of the
dock's `call`.

| action | the dock sends (beside `type: "CLIENT_PLUGIN_REQUEST"`, `channel`, `action`) | answered |
|---|---|---|
| `outside-list` | `{ id }` | `{ id, ok: true, lines: [{ app, via, host, at, refused? }] }`: the channel's app's lines of who is signed in, allowed and refused, by via, then host; `at` in ms; `refused: true` on a line the person refused, and no such member on one that is allowed |
| `outside-add` | `{ id, app, via, host, asked: { app, via, host, shown_ms } }` | `{ id, ok: true }`: the line is written ALLOWED (a refusal of it goes); said again for a line that is there: the same, nothing changes (`at` stays) |
| `outside-refuse` | `{ id, app, via, host, asked: { app, via, host, shown_ms } }` | `{ id, ok: true }`: the line is written REFUSED (an allowance of it goes); said again: the same, nothing changes |
| `outside-remove` | `{ id, app, via, host }` | `{ id, ok: true }`: the line is taken away, allowed or refused; for a line that is not there: the same |

`id` is a number. The answer is `{ type: "CLIENT_PLUGIN_MESSAGE", channel, payload:
{ kind: "reply", id, ok, … } }`, and the same members are also beside `payload`, with
`action: "reply"`. A refusal is `{ id, ok: false, why }` and nothing changed.

**Who may call it:** the dock's top page, and nobody else. Not an app's page, at its
own address or in the dock; not a plugin (there is no host call); not a frame of the
dock's origin under another page.

**What the supervisor checks itself**, in this order:

| `why` | the check |
|---|---|
| `not-the-dock` | `event.origin` is `home.<network>` in this frame's own scheme and port, AND `event.source` is this frame's parent, AND that parent is the top window; and the channel is named `dock/<app>`. An app's page has another origin whatever it names its channel; an app's page in the dock talks to its own frame, whose parent is not the top; the same actions on any other channel are refused |
| `not-signed-in` | who the dock is entered as, read by the frame from its own records at each message (the message does not say). Nobody: refused |
| `not-this-app` | the line's `app` is not the channel's app; or, for an ADD or a REFUSAL (the two answers to one question), the dock carries no page of that app to this frame (no open channel that is the view of that app other than `dock/<app>` itself). The dock's own app needs none: its page is the top page. A list and a remove need no page: settings read and shrink the list of an app that is not open, and neither allows anything |
| `not-a-line` | `app` or `via` is not an account name as the store takes one; `host` is not a domain name of two labels or more in lower case, alone or with a port after it (no scheme, no path, no number; a port is 1 to 65535, written plainly); in an add or a refusal, `asked` is not the same triple with a number `shown_ms` |
| `too-soon` | in an add or a refusal, `shown_ms` under 1200 |
| `full` | the (app, via) has 16 ALLOWED hosts and this would be another. A refused host is not one of the 16. (Refusals are bounded by themselves and never answered `full`: of refused hosts an (app, via) keeps the 16 last written, and a seventeenth takes the oldest away, so that host is asked about again) |
| `unavailable` | (not one of the dock's six) the browser refused the storage the list is in |

**What it takes on the dock's word: the press.** A line is added because the person
pressed "Allow" on a question the dock drew in its own page (`asked` is that question
and how long it was up), and written refused because they pressed "Don't allow" on
it. The supervisor cannot see the press: a browser gives a press
to the page it was made in, to the pages above it and to same-origin frames below,
not down to a frame of another origin, which is what the supervisor's frame is under
the dock's page. Also the dock's word: that the channel it carries for an app is a
page the person is looking at.

**Why that adds no new trust.** The dock's page is the network's own client at an
account no app can take, not an app author's code. It already starts every app the
person sees, speaks for each of them to the supervisor's frame, and draws every
consent sheet: a dock that lied about a press could already show the person anything
and have any app's own actions signed. If the supervisor is to hold the press itself,
"Allow" has to be drawn in a frame of the supervisor's own origin, which then sends
the add; the actions stay as they are.

**What did not change:** what a plugin may fetch and how the list is enforced (the
rule above; `/outside.html` still reads the list itself). The dock may write a host
with its port, as the list's other writers may: a server a person names is seldom at
the scheme's own port. A host is kept exactly as it was written, so `a.example` and
`a.example:8443` are two lines, each added, listed and removed by itself. (For a host
of files the dock still writes no port: that is the rule of Home's question about
such a host, not of this list.) No exception for development: no `http` host, no map
of ports. (Safari, where the list is per top-level site: not looked at for this.)

**Several hosts, asked once.** An app that needs several servers at once asks the
dock for them together (`dock.hosts.allowList`, one to eight hosts), and the dock
puts ONE question: a sheet with a row and a tick for each host it may ask about
(Home `ui/src/hosts-list-core.ts`). Nothing of that is new here. On "Allow" the dock
sends one `outside-add` for each ticked host, one after the other, each in the form
above with how long the sheet was up; each is checked by itself, and each line is
kept, listed and removed by itself. The 16 hosts of an (app, via) are counted at each
add: a host whose add is refused is answered no to the app, and the others stand.
For each host that was NOT ticked the dock sends one `outside-refuse`, as for "Don't
allow" on the question about one host (the refusals first, then the adds); a sheet
that is closed sends nothing and keeps nothing.

**"Don't allow" is kept in the same list, and what the dock does by it.** (Home
`ui/src/hosts-core.ts`, `ui/src/hosts-lines.ts`.) Before it puts a question the dock
reads the app's lines (`outside-list`): a host whose line is allowed is answered yes
with nobody asked; a host whose line is REFUSED is answered no with nobody asked,
until the person takes the line back. Where the list cannot be read nobody is asked
(it is not known what was refused) and the app hears that it failed. The dock's
Settings draws both kinds from this one list, "May contact these hosts" and "Asked
and not allowed", each row with its "Remove", which is `outside-remove` for either.
The dock writes nothing about hosts to the account's settings: no answer to its
question, and no taking back, is a transaction. A refusal the supervisor could not
write (`unavailable`, or one of the checks above) is not kept anywhere: the app is
answered no all the same, and the person is asked again at its next ask on a press.

**After an answer the dock asks nothing for a moment.** A browser goes on counting a
press as the person's for about five seconds, and the press the dock reads is its own
page's: the press on its own "Allow", "Don't allow" or close would count for the
next question. So for 5.5 s after any answer (`ANSWER_HOLD_MS`, Home
`ui/src/hosts-core.ts`, read by the question about one host and about a list alike)
an ask from any app is answered as one made with no press is: no question, and yes
only for a host that has its line already.

Tests: `ui/src/host/outside-dock.test.ts` (the checks, on the store's in-memory form,
that `outsideIfAllowed` goes by a line so added, and that it does not go by a refused
one) and `ui/src/host/outside-store.test.ts` (the store itself, in memory and in
IndexedDB on a fake of it: the rows, allowed or refused and never both, one account's
not another's). In a browser on a node, with real windows and the browser's own
IndexedDB, the dock's side of the four actions is walked by Home
`ui/e2e/outside-hosts-node.mjs`, which also reads the list in the `/host.html` frame.

## Open

- An allowance per exact host (built) or per domain with its subdomains.
- Whether an allowance can be limited to GET.
- The list across several devices (what was refused as much as what was allowed),
  and on Safari across sites (`hostdb`).
- Per app only (the owner's words) or the triple (built): dropping the middle member
  means any plugin a page reaches spends that page's allowance.
- The browser's question where there is no dock (a page at its own address): still
  `not-allowed`. In the dock the question and the list's screen are the dock's.
