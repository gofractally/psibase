# Terminal host

[Client plugins](../client-plugins.md) / [Hosts and views](hosts.md)

## The terminal's host is a process of its own

[Implementation and test coverage](process.md) distinguishes attached terminals from private processes.

The broker is a process of its own, as the vault is: `clpsi broker serve`, one per (home,
chain, user). It is started on demand by the first clpsi that finds none; it takes the
user's lock (`<home>/<chain>/<user>/broker.lock`) and listens on
`<home>/broker/<digest of chain and user>.sock` (a socket's path is bounded: 104 bytes on
macOS), where `<home>` is `~/.clpsi` or `$CLPSI_HOME`; a start race is settled by the
lock. It runs the
broker, every plugin instance, and every terminal's view instances. EVERY attended clpsi,
the first included, is a thin terminal attached to it: it sends keys, pointer presses and
its size, receives composed frames, and runs no wasm. The process exits when its last
terminal has gone, after a grace of a few seconds (so that a `clpsi call` right after
another finds it warm). No terminal owns the plugins, so there is no takeover and no
election: if the broker process dies, each terminal says so in words and offers to start
it again (plugins rebuild from the node; persistent tables are on disk; calls in flight
fail as `instance-ended`).

- Protocol: length-prefixed pssz records. First a hello with a protocol version and the
  terminal's size. Terminal to broker: `key`, `mouse`, `resize`, `bye`. Broker to
  terminal: `frame` (the grid), `notice`, `ended(why)`. It grows by new message kinds and
  trailing optional members; a version the other side does not know is refused in words.
- Plugins are one per user (one state, one subscription at the node). Views and
  navigation state (the app in front, the home screen's selection, what is typed) are per
  terminal. A plugin's events go to every terminal's views: an open screen in one
  terminal shows what was done in another without a key.
- A host question (approve a transaction, a passphrase) is shown only at the terminal
  whose input caused it and cannot be answered from another. A presentation for another
  app's request goes to the terminal whose call needed it. The vault process is unchanged
  and only the broker process talks to it; the passphrase question for unlocking is a
  host question like the others, so it goes to the terminal whose input needed the key
  (for a `clpsi call`: that process's own terminal, or the failure "the key is locked"
  where nobody is there).
- `clpsi call` and `clpsi session` attach by DEFAULT when a broker process runs and START
  one when none does; `--private` runs a broker of the process's own, as before (tests
  that need isolation use it and say why). A script's call behaves the same attached or
  private: same answers, same failure kinds, `--at-least-block` unchanged.
- Another user on the same home has their own lock, socket and broker process. The
  home's session still names one user: when it changes, the broker process of the user
  that was ends its terminals with step A's notice (whole screen, Enter).
- Security: the directory 0700, the socket 0600; the peer's uid is checked on accept and
  anything else refused; the sender of every message is the connection, never a field; a
  terminal can send only input, never envelopes.
- Tests (two or more real processes): one plugin instance and one subscription at the
  node; a permission given in terminal A appears on B's open screen without a key; a
  question raised in A cannot be answered from B; the broker process outlives the
  terminal that started it while another is attached; it exits after the last one and the
  grace; killing it leaves both terminals saying so and able to start it again; a
  connection from another uid is refused; `clpsi call` attached changes what an open
  screen shows, at once, with no read; a call attached and a call `--private` give the
  same answers and failure kinds.

## The landing page is an app; signing in is the host's

- **The landing page is an app's view, as on the web.** The network's `www` has a client
  plugin and a view for each client, like any app. Signed out it shows the network, its head
  block ticking, "Sign in" and "Create an account"; signed in, the user's apps as cards. A
  client started with no app opens it, and one key always comes back to it. It is not host
  chrome: the host only says which apps it can open (`apps`), opens one (`open`), and frames
  whatever is in front.
- **A card is the app's own to say.** A client plugin may have the method
  `card() -> { title, lines, notice }` (a convention, documented in
  `rust/psibase_client_plugin/src/card.rs`; the successor of legacy `host:home/view`). The
  landing page's plugin asks each app's plugin for it through the broker; a plugin without it
  gets a card that is its name. A plugin answers `card` to its own view and to the landing
  page without asking the user (it is the user's own summary on the user's own home) and to
  nobody else. An app's events go to its own views only, so the landing page asks the cards
  again every second or two while it is looked at; a card is answered from what a plugin
  holds, with no request to the node.
- **What needs no account needs none.** A broker for nobody (the guest) gives every plugin
  `login("", service, chain)`; public reads work; nothing reaches the vault. The chain's head
  is a host subscription that asks nothing of any service (`host.subscribe_head`), so a
  plugin whose app has no service of its own can show that the network is alive. On a node
  that answers only whom it can tell apart, the host asks for a guest's token with a key it
  makes for the occasion (the user's keys have no part in it); such a node tells a guest of
  blocks only and closes the socket of one that asks a service's query, so the host does not
  send a guest's subscription: it fails as `not-signed-in`, paced like any that came to nothing.
- **Signing in is the host's own screen.** No view draws it and no module sees a key, a key
  file's path or a passphrase: a view asks for it (`sign_in`), and the host draws it, takes
  the key from its vault or from a file, asks the node whether that key is the account's, and
  on success ends the session and starts that user's (one user per broker). Signing out and
  signing in as somebody else go the same way.
- **A person's settings are the host's own screen too.** In a browser the dock's page shows
  them. In a terminal the dock has no view, and the client shows them itself: no view draws
  that screen or sees one of its keys. A view asks for it (`settings`, beside `sign_in`,
  `sign_out` and `switch_to` in the calls a view has to its client: a notification with no
  argument and no answer); the landing page has a key for it beside signing in and out. The
  host brings the screen up only for the view the person is in (the one in front, with no
  screen of the host's own over it, and not one brought up for another app's decision) and
  only after a key the person gave that view: what a view asks of itself, on a clock or in a
  loop, brings nothing up, so no view can keep the screen coming back or stand in the way
  home. It is one screen however often it is asked for, and what a view asks while it is not
  heard is dropped, not kept; and the view is told nothing: not that the screen came up, not
  what was chosen there, not that it was left. A client from before the call refuses it as
  any call of a view that it does not know, and tells a notification's refusal to nobody:
  the view's key does nothing there.

## Finding the way: keys, pointing, and what is the client's

- **The way home is the client's.** One key (in `clpsi`: F1, also Ctrl-G) goes from any app to
  the landing page, and from the landing page back to the app the user came from. The client
  never sends that key to a view, so no view can take the way home away; the client's bar
  says it. The bar itself is the client's too: pointing at its name is the home key, pointing
  at the account opens the client's sign-in screen.
- **Esc is the view's: back one level.** At its top level a view leaves (`quit`), and the
  client shows the landing page. _Enforced:_ a view that does nothing with Esc twice in a row
  is left by the client.
- **Pointing is a key.** A frame carries _hit regions_: for a part of what it drew, the key
  that part stands for (`Hit { x, y, cols, rows, key }`; in a terminal view
  `term::hit(area, key)` while drawing). The client turns a press inside a region into the
  same `key` message that key would send, so a view has one path for what the user asks, and
  a client with no keyboard (a window, a page) drives a view written for keys. A key may be a
  word of the view's own that no keyboard sends (`row:7`). A press outside every region
  reaches the view as a `mouse` message. Regions are of the view's region only: nothing a
  view declares reaches the client's frame, as nothing it draws can use the client's colour.
