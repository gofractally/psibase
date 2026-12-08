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
4. No plugin and no page of an app can write the list: there is no host call for it.

## Where the policy is, and why the request has a page of its own

`packages/user/Supervisor/postinstall.json` sets one policy for an exact path or `*`
(everything else; `sites` has no prefix). The shared worker's script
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
another frame) → its one hidden child `/outside.html` (`host/outside-client.ts`) →
`fetch` with `credentials: "omit"`, `redirect: "manual"`, `referrerPolicy:
"no-referrer"`, `cache: "no-store"` (`host/outside.ts`).

**`/outside.html` trusts nobody's word that a host is allowed**: it reads the user's
list itself and refuses what is not on it (`outsideIfAllowed`). It answers only its
parent, only a parent of its own origin.

### What runs in `/outside.html`, and what a compromise would reach

It loads three scripts of the supervisor's own origin and nothing else (checked on the
built package): its own (`src/outside-frame.ts`, about forty lines), the chunk
`outside-page` (`outside.ts`, `outside-store.ts`, `storage-keys.ts`, `failure.ts`), and
the build's 6 KB `page-shared` (Vite's preload helper, the guest-session reader, the
origin rule; it imports nothing). No plugin, no broker, no legacy supervisor, no key
store, no `wasm`, no worker, no frame, no script of another origin (`script-src
'self'`, and `default-src 'none'` for the rest).

The trust the policy now places in that page: **if the supervisor's own bundle were
replaced** (its site's files changed by whoever controls the `supervisor` account),
a script there could send to any https host whatever a script of the supervisor's
origin can read: the user's list, the plugins' tables, and, by framing or calling the
supervisor's other pages, what they hold. That is no more than a compromised
supervisor could already send to any host OF THIS NETWORK (an account of its own),
so the new reach adds a direct way out, not new data. Nothing an APP serves runs in
that page.

## What `https:` opens and what it does not

`fetch`/XHR/`sendBeacon`/EventSource to any `https://` host and port, from that page
only. Not `http:`, `ws:`, `wss:`; nothing for frames, scripts, images, forms or
navigation.

## Where the list is kept

- **Browser:** IndexedDB of the supervisor's origin, database
  `psibase-client-host-outside`, key `[chain id, user, app, via, host]`, value
  `{ at }` (`host/outside-store.ts`). No credential. Removed by `clearHostState` with
  everything else the host keeps (one app's rows where one app is cleared).
- **clpsi:** `<home>/<chain id>/<user>/outside.json` (0600), the same rows
  (`rust/clpsi/src/outside.rs`).
- **Safari:** storage of the framed supervisor is per top-level site (`vouches.ts`,
  #2376). A row is read under the page of the app it is for, which is where it is
  used; a screen on another site does not see it. Not found is never allowed. One
  place for every page needs the node's `hostdb`, which is not on head.

## For the settings screen (not built), and for a developer or a test now

```ts
// packages/user/Supervisor/ui/src/host/outside-store.ts
type Allowed = { app: string; via: string; host: string; at: number };   // via === app: the app's own plugin
list(chain, user): Promise<Allowed[]>                                    // by app, then via, then host
set(chain, user, app, via, host, allowed: boolean): Promise<void>        // add or remove one; refuses what is not an app or a host
```

The screen shows `allowanceText(app, via, host)`: "bridge may contact H" /
"bridge, through relay, may contact H", and before adding one, `ALLOWING_MEANS`: "It
can send that host anything it knows about you here. The outside host learns which
network you came from (the Origin header)."

Until the screen exists the list is filled from the supervisor's own context only:

- **Browser:** `outsideHosts.list(user)` and `outsideHosts.set(user, app, via, host,
  allowed)` in the `/host.html` frame (the console with that frame chosen; a test's
  script evaluated in it). A page of an app is another origin and cannot reach the
  object; a plugin is a wasm module with no objects; no message the frame answers and
  no host call leads to it.
- **clpsi:** `clpsi outside` (the list), `clpsi outside allow <app> <host> [--via
  <app>]`, `clpsi outside remove …`.

## Open

- An allowance per exact host (built) or per domain with its subdomains.
- Whether an allowance can be limited to GET.
- The list across several devices, and on Safari across sites (`hostdb`).
- Per app only (the owner's words) or the triple (built): dropping the middle member
  means any plugin a page reaches spends that page's allowance.
- The browser's question (a round like `switch.html`) and the list's screen.
