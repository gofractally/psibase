# Outside hosts: an app reaches another network only through the user's list

gofractally/psibase#2456. Step 1: the facts from the code, and what is proposed.
Nothing is built yet. Where this says PROPOSED or OPEN it waits for a word.

## Where the policy is set today, and which pages it covers

`packages/user/Supervisor/postinstall.json`, seven `sites.setcsp` actions. `sites`
knows two kinds of path only: one exact path, or `*` (every other file of the site;
`Sites.cpp`, `setCsp`). There is no prefix.

| path | `connect-src` today | what runs there |
|---|---|---|
| `/host.html` | `'self' blob: {{root}} *.{{root}}` + the two x-events sockets | the host of client plugins (`src/host-entry.ts`), or its relay to the shared worker |
| `/arrive.html` | the same | the arrival step of a round |
| `/index.html` | the same | the LEGACY supervisor: transpiled plugin components, third-party code |
| `/signed-in.html`, `/switch.html` | the same | sign-in probe, the switch question |
| `/cli-login.html` | none (`default-src 'none'`) | the terminal's login page |
| `*` | the same as `/host.html` | everything else: `sign-in.html`, `prompt.html`, `password-field-test.html`, **and every script under `/assets/`, the shared worker's included** |

The host runs in one of two places (`src/host/frame.ts`): a SharedWorker
(`/assets/worker-<hash>.js`, one per user and chain) or, where there is none
(a browser without SharedWorker, or `?host=frame`), inside the `/host.html` frame. A worker's policy is
the one served with ITS script, so the worker is under `*`, whose name changes with
every build and cannot be given a policy of its own.

**PROPOSED:** `https:` is added to `connect-src` of `/host.html` ONLY. The request
is always made by the `/host.html` frame of the page that asked: a host in the
worker hands it to that frame over the port it already has (`remote.ts`, beside
`token`, `submit`, `refused`). `*`, `/index.html` and the rest stay as they are, so
the legacy supervisor's plugins, the sign-in pages and the worker gain nothing.

## What else runs in `/host.html` and could now connect out

- `host-entry.ts` and its chunks (this origin, `script-src 'self'`), and
  `/common/common-lib.js` (this origin). No script of another origin can load:
  `default-src 'none'`, `script-src 'self' 'wasm-unsafe-eval' blob:`.
- `supervisor.wasm` (the broker) and each app's `client-plugin.wasm` /
  `cli.view.wasm`. A module is instantiated by `host/wasm-module.ts`, which REFUSES
  any import other than `psi.send`, `psi.log`, `psi.now_ms` and six inert WASI
  stand-ins (`fd_write`, `environ_get`, `environ_sizes_get`, `clock_time_get`,
  `proc_exit`, `random_get`: no file, no socket behind them). So a plugin has no
  network of its own: confirmed. Everything it does goes through `send`, as an
  envelope the broker routes; the host serves the `host` calls.
- The vault's frame (`frame-src vault.{{root}}`): another origin with its own policy.
- `blob:` is in `script-src`/`connect-src`; nothing under `src/host/` or
  `host-entry.ts` makes a blob URL today. To be checked again at step 3 on the
  built bundle.

## What `https:` opens and what it does not

Opens `fetch`/XHR/`sendBeacon`/EventSource to any `https://` host on any port. Does
NOT open `http:`, `ws:`, `wss:` (the two x-events sockets stay the only ones), and
changes nothing for frames, scripts, images, forms or navigation.

Three things the browser adds that the terminal does not have:

- **CORS.** The answer is readable only if the outside host allows the supervisor's
  origin (`Access-Control-Allow-Origin`); a body that is not a "simple" type costs a
  preflight. A psibase node answers `*` where the service asked allows other origins
  (`psinode-http/src/handle_request.rs`, `set_cors`). The relay builder must check
  the proof endpoint of the other chain does.
- **`Origin` is sent** and cannot be withheld: the outside host learns the name of
  the user's network. No `Referer` (`referrerPolicy: "no-referrer"`), no cookie
  (`credentials: "omit"`), no header of ours.
- A redirect is not followed (`redirect: "manual"`); the answer is then "the host
  redirected", with no location.

## Whose list is consulted when a plugin calls through another app's plugin

What the code gives the host for every host call (`host/broker.ts`, `HostCall`):
`app` (the app whose plugin makes the call), `origin` (the app whose view started
the chain of requests) and `root` (the page's own call at the root, 0 if none).
`pageThatAsked(open, root, origin)` (`host.ts`) returns the page only if that call
is still open and the page is of `origin`: the host knows which page made which
call without trusting the broker. A subscription's update, a timer and an event
have `root` 0 and are refused. clpsi has the same three fields and `whose(root)`.

Bridge's page calling relay's plugin gives `app = relay`, `origin = bridge`.

- Keyed by the PAGE's app alone: any plugin bridge's page reaches spends bridge's
  allowance. It cannot reach a host the user did not allow, but a plugin of X,
  reached from Y's page, can send what X knows of the user (more than Y knows) to a
  host the user allowed with Y in mind, and can raise a question in Y's name for a
  host of X's choosing.
- Keyed by the PLUGIN's app alone: any page that calls relay's plugin can have it
  carry to a host the user allowed for relay somewhere else.

**PROPOSED RULE:** an allowance is the triple (page's app, plugin's app, host). The
page's app is `pageThatAsked(...).app`; the plugin's app is `call.app`. Where they
are equal it reads "bridge may contact H"; where they differ, "bridge, through
relay's plugin, may contact H", and the question says exactly that. So a plugin of
X reached from Y's page uses only what the user allowed for that pairing, never
what was allowed for Y's own plugin. If the owner wants the list per app only, the
middle member is dropped and the first bullet above is what is accepted.

## Asking the user: the browser host has no surface to ask on

The task says "through the existing `ask` path". In clpsi that path exists
(`driver.rs`, `"ask"`: the terminal's own question, `--yes`, "nobody is here to be
asked"). **In the browser it does not:** `host.ts` answers `ask` with
`declined: this client cannot ask that question yet`, and `consent.ts` refuses a
transaction that needs confirming for the same reason (the consent page is not
built). The host frame is invisible, and the host never asks through an app's page.

So in a browser an unlisted host can only be REFUSED until there is a surface.
OPEN, one of:

1. Refuse with a kind of its own (`not-allowed`) that names app, plugin and host;
   the list is filled from the settings screen (step 5) only. Nothing new to trust.
2. A page of the supervisor's own, opened as a round like `switch.html` (top-level,
   the supervisor draws it, returns to the app). On Safari what it writes at top
   level is not what the framed host reads (below), so it needs the shared store.
3. The app's page shows the host's words. Rejected: the page is what is asking.

I propose 1 now, and 2 with the settings screen, as one piece of shared UI.

## Where the list is kept

The supervisor's per-user state today (`host/storage-keys.ts`): IndexedDB of the
supervisor's origin (`HOST_TABLES_DB` plugin tables, `HOST_VOUCHES_DB`,
`HOST_HABITS_DB`) and one localStorage item per user (the floor). All of it is
removed by `clearHostState`.

**PROPOSED:** one more IndexedDB database of the supervisor's origin, key
`[chain id, user, page app, plugin app, host]`, value `{ at }`, behind an
`OutsideStore` interface as `VouchStore` is, removed by `clearHostState`. No
credential in it. clpsi: one file beside its tables
(`<home>/…/<chain>/<user>/outside`), the same rows.

**Safari:** storage of the framed supervisor is per top-level site
(`vouches.ts`, #2376). A row written under bridge's page is read under bridge's
page, which is where it is used, so the CHECK works there; but a settings screen
on another site does not see it, and a row written by a top-level supervisor page
is not seen by the frame. It fails closed (not found is never allowed). The list
needs the store that is one for every page (the node's `hostdb`, not on head) for
the screen to be one place on Safari.

## The call (PROPOSED; fixed at step 2, and this section is then the contract)

```rust
// rust/psibase_client_plugin/src/host.rs, trait Api = "host"
fn outside(host: String, request: OutsideRequest) -> OutsideResponse;

pub struct OutsideRequest {
    pub method: String,        // "GET" or "POST"
    pub path: String,          // begins with "/", query included; no fragment
    pub content_type: String,  // of the body; empty with no body
    pub body: Vec<u8>,
}
pub struct OutsideResponse {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,         // at most 1 MiB; more is a refusal, not a cut
}
```

`host` is a DNS name, optionally `:port`, lower case, matched EXACTLY as the list
has it: no wildcard, no parent domain, no IP literal. The request is
`https://<host><path>`. 20 s for the whole exchange. Failures are values with a
kind: `not-allowed` (not on the list; says app, plugin, host), `host` (no page
asked, not https, a bad name, redirected, over the cap, timed out, unreachable).

OPEN: exact host or a domain with its subdomains; whether an allowance can be
limited to GET; ports other than 443; the list across several devices.

## The settings screen (step 5): data shape and its two calls

```ts
type Allowed = { app: string; via: string; host: string; at: number };  // via === app: the app's own plugin
list(): Allowed[]                      // of the signed-in user on this network
set(app, via, host, allowed: boolean)  // add or remove one
```
