# The web terminal: clpsi in a page

`cli.<network>` shows a terminal in the browser and gives what `clpsi` gives
in a real one: the same landing screen, the same navigation, the same app
screens. Issue: gofractally/psibase#2439. Branch: `claude/cli-web-terminal`.

RESULTS-PLACEHOLDER

## What it is made of

| Part | Where | What it does |
|---|---|---|
| the page | `ui/` | xterm.js with its WebGL renderer; keys, pointer, paste; the browser's file chooser; the supervisor's frame |
| the shell | `host/` → `/cli-host.wasm` | clpsi's own `screen.rs` (included by path: the frame, the bars, the reserved colour cannot drift), and a port of clpsi's navigation (`tui.rs`) and view routing (`views.rs`) |
| each app's screen | the app's own `/cli.view.wasm` | THE SAME FILE clpsi loads from the app's site, byte for byte; run as a wasm module in the page with three imports (`psi.send`, `psi.log`, `psi.now_ms`) and nothing else |
| each app's logic | the app's `/client-plugin.wasm` | runs in the supervisor's host, as for every page; the broker (`supervisor.wasm`) is the one every host shares |

A view's request goes: view → shell (refused there unless it is for the
view's own app's plugin) → the supervisor's frame, on a channel the page
opened as that app's view → the broker → the plugin. Signing is where every
page's is: the supervisor's frame and the vault. No key and no token is in
the `cli` page.

### Why a port and not clpsi's own session code

`screen.rs` is pure and is shared as it is. `tui.rs`'s `App` (what is in
front, F1, Esc, the pointer) is written against clpsi's native `Driver`
(tokio, wasmtime, the event socket, the vault's process), and it holds the
broker itself; in a browser the broker is the supervisor's, behind
messages, and nothing may block. Making `App` generic over both would have
been a rewrite of clpsi's session under its tests. So `host/src/shell.rs`
is a port of `App` and `Views`, with the same sentences, checked by its own
tests (16) and by running the landing page's real view under it. What can
drift is that file; what cannot is everything drawn around a view.

## The one trust allowance

`packages/user/Supervisor/ui/src/host/shell.ts` says it in full. In short:

- THE RULE: a page reaches its own app's client plugin and no other, and
  the app is read from the page's origin, never from a message; a
  transaction is signed unasked for a page only if its actions are that
  app's own. It exists because the origin is the only thing about a page
  the browser vouches for: a page that could name the app it speaks for
  could read any app's data of the user's and have any app's actions
  signed.
- WHY `cli` IS ADMITTED: it is the network's own client, as the supervisor
  is: a system package installed at boot, at an account no app can take.
  It runs each app's own view in a wasm sandbox and carries what that view
  sends to that app's plugin only.
- WHAT IT IS: a channel opened by a page of the account `cli` with
  `view: <app>` is that app's view. From any other origin such a request
  is refused whole. The session is still `cli`'s own (who `cli` is entered
  as in this browser). Signed unasked for such a channel: the named app's
  own actions and the pinned fuel refill; never a standing permission,
  never evidence, never an account-control service's action (`accounts`,
  `auth-*`, `setcode`, `staged-tx`, `packages`, `transact`). The same mark
  is checked in three places a transaction passes: the host, the frame
  that signs, the key store's side.
- ALSO GIVEN TO THAT PAGE ONLY: the app's `/cli.view.wasm` and its plugin's
  schema (fetched by the host as the user; both are what the app
  publishes), and the user's own files for a plugin that asks
  (`pick_files` and the calls that go with it).

Tests that another origin is still refused: `host/shell.test.ts` (23), and
the last step of the browser test (a page of `www` that names a view is
answered nothing).

## The user's own files

The interface is the one clpsi already has
(`rust/psibase_client_plugin/src/host.rs`: `pick_files`, `file_info`,
`read_file`, `save_file`, `write_file`, `finish_file`): a plugin asks, the
client shows a chooser of its own, the plugin gets numbers. No interface
was changed for the web. In the page:

- the terminal first shows its own question, in the client's colour, naming
  the app ("ipfs asks for files of yours"); Enter opens THE BROWSER'S file
  chooser inside that key press; Esc chooses nothing;
- a handle is the supervisor host's own number, good for the app it was
  given to while the page that holds the file is open; another number, and
  another app's, are refused in the same words;
- a chooser is shown only for a request the app's own view started;
- a file to keep (`save_file`) is saved by the browser as a download when
  it is whole.

## Choices made (for review)

1. **xterm.js + its WebGL addon**, MIT, bundled in the page (no CDN).
2. **`cli` is in all three default sets** (DevDefault, ProdDefault,
   PrivDefault), like Supervisor: it is "installed at boot".
3. **`cli` is a public app** (`setPublic`): a visitor sees the landing
   screen and signs in from it, as clpsi starts. Someone signed in to the
   network is entered quietly (`account.enterQuietly`).
4. **Account-control services cannot be driven from the terminal** (see
   above). clpsi itself has no such limit; this is the narrower choice.
5. **Signing in, out and switching account are the browser's own rounds**
   (the shared account module). clpsi's sign-in screen, key hand-off and
   vault are not in the page at all.
6. **`q` on the landing page and Ctrl-C leave for the network's home
   page** (there is no shell to return to). Ctrl-C with text selected
   copies it instead.
7. **The head block on the bar comes from the landing page's plugin**
   (`www`'s `head_changed`): a page has no event socket of its own.
8. **A plugin's schema is given to the page by the supervisor's host**, so
   that the page converts a view's packed messages with the same code the
   broker uses (`reflect.rs`, included by path) and the supervisor's
   message path stays JSON, as for every page.
9. vserver's plugin gained `prices()` (the service's existing queries;
   the service is unchanged) and its view shows prices and the last
   charges. The same view file runs in clpsi.
