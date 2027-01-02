# Shared terminal process

[Client plugins](../client-plugins.md) / [What is built](status.md)

See [terminal host](terminal.md) for the design. `brokerd.rs::socket_path` takes
the first 16 hexadecimal digits of the SHA-256 digest of `chain/user` for the socket
name. Both the broker and the vault start new sessions: `vaultd.rs` calls
`brokerd::own_session`, which uses `setsid`.

## Process lifetime and tests

- **The terminal's host as a process of its own, stage 1** (`rust/psicl/src/brokerd.rs`;
  `wallet_test.py` C19 and the whole wallet run through it). A signed-in user's `psicl open`
  (also `--headless`) is a terminal of `psicl broker serve`, started on demand: the terminal
  sends `hello`, `key`, `mouse`, `resize`, `bye` and is sent `frame`, `notice`, `ended`
  (pssz records behind a 4-byte length; a frame says how many of the terminal's records it
  answers, so a script's screen is never the one before its key). The process holds the
  user's lock, checks the peer's uid before it reads anything, stays for a grace (3 s) after
  its terminal has gone, and ends at once when its session is over (signed out, signed in as
  another). _The socket is not beside the lock:_ a socket's path is bounded (104 bytes on
  macOS), and `<home>/<chain id>/<user>/broker.sock` does not fit; it is
  `<home>/broker/<digest of chain and user>.sock`, in a directory of its own (0700; the
  socket 0600). _Settings:_ a terminal's hello names what it would start a process with (the
  node, `--dev`, the `PSICL_*` variables, who is signed in, the session's token as a digest);
  a process started with something else ends if no terminal is attached (a new one starts)
  and otherwise refuses in words that name the setting. _The passphrase_ a terminal's
  process was given (`$PSICL_PASSPHRASE`) is in its hello only when the directory and the
  socket are the user's alone, is held for that connection's questions and dropped with it;
  otherwise the key counts as locked for that terminal. A guest's session and `--private`
  (`$PSICL_PRIVATE`) run a broker in the terminal's own process. If the process ends under a
  terminal, the terminal says so on the whole screen and starts another on Enter. A
  terminal waits for a process it started by listening for the line the process writes
  when its socket is bound (at most 30 s), and for a lock to be let go of by waiting for the
  lock (at most 2 s): nothing is tried again on a timer.
  _The process is no terminal's:_ it is started in a session of its own (`setsid`), with no
  controlling terminal, its input nothing, its error stream (and its output, once it has
  said that its socket is bound) its log, `<home>/broker/<digest>.log` (0600). A hang-up
  of the terminal that started it is not its to hear. _An app that does not open_
  inside the process is said to the terminal that asked, in the words a private psicl
  says; the process and its plugins stay for the next terminal.
  _The interactive terminal is tested in a real pseudo-terminal_
  (`rust/psicl/tests/pty_test.py`, against a node; not in ctest): the bytes of arrows,
  Enter, Esc, F1, Ctrl-G, Ctrl-C and presses of the pointer; the window's size changed;
  the window closed (a hang-up); a second terminal while one is attached; the process
  killed under a terminal and started again on Enter; an app that does not open; and the
  same with `--private`. It holds that a terminal leaves its tty as it found it (termios
  equal, the alternate screen left, the cursor shown, the mouse let go of) and that after
  the last terminal and the grace there is no process, no socket, and the lock is free.
  _What the pty test found besides:_ a psicl that runs wasm in the terminal's own process
  (`--private`, a guest) ended at a resize of its window in
  one run of ten, on macOS, with `mach_msg failed with 268451845`: wasmtime's thread for
  traps there waits in `mach_msg` and aborts the process when a signal (here SIGWINCH)
  interrupts that wait. Every engine of psicl is now made without that thread
  (`wasm::config`: traps by signal handlers, as on every other unix).
  _The vault process is detached the same way_: whichever psicl starts it (the broker
  process, `--private`, a guest, `psicl login`, `psicl key`, `psicl call`), it runs in a
  session of its own, and closing that terminal or its Ctrl-C does not end the vault or
  lock the keys under the other psicl of the home.
  _What a plugin keeps in memory outlives a terminal_ (it lasts as long as the process:
  "declined, not again in this session" holds for the next terminal within the grace).
  NOT built (stages 2c and later): `psicl call` and `session` attached (stage 2d), the
  cross-terminal display tests with two real terminals (stage 2c), and the tests with
  several processes. A connection from another uid is refused by one comparison that a unit test
  holds; no test makes such a connection (it needs a second account on the machine).

## Multiple terminals

- **The terminal's host as a process of its own, stage 2a and 2b: every terminal of a user in
  ONE process** (`rust/psicl/src/views.rs`, `driver.rs` `Terminal`, `brokerd.rs` `serve`).
  Nobody is told `busy`: a second, third `psicl open` of a signed-in user attaches to the
  process that runs, and there is one instance of each plugin, one event socket and one
  vault client for all of them. _Views_ are run by the process OUTSIDE the broker, a set per
  terminal (the broker has room for one view per app); to the broker the process is an
  outside requester whose requests it stamps as the app's view's. _What is a terminal's
  own:_ its screen (what its views drew), what is in front, its sign-in screen, its
  notice, its questions, and what its person gave beforehand (`--yes`, the passphrase of
  its hello, `--at-least-block`, whether a browser may be opened). _Whose a host call is:_
  the terminal whose view made the request at the root of the chain of requests the call
  serves (the broker's `root`; the process keeps which terminal's view made it, also for
  a message a view sent without wanting an answer). A question (`host.ask`, "Sign this
  transaction?", the passphrase of the key) is put before THAT terminal and is answered
  only there; a view is presented (`host.present`) on that terminal; `--yes` and the
  passphrase one terminal gave are never used for another terminal's transaction; a
  read's and a push's block (`--at-least-block`) is the asking terminal's. _What is
  nobody's_ (a plugin acted of its own accord, on an event or a timer; or the terminal has
  left) is never put before whoever is attached, and it is not the user's "no" either.
  _A transaction no view asked for is not signed_, whatever kind it is (one that crosses
  apps, one under a standing permission, one a plugin sends of its own accord with
  `--yes` given): it is refused whole before anything is packed or asked, as the browser
  host refuses one no page asked for, `host: no view asked for this transaction` (the
  broker's `root` is 0), or, where the view's request it answers has ended since or was
  another app's view's, with the sentence that says so (`driver.rs` `view_that_asked`).
  _The one way through for it is the [BACKGROUND branch](signing.md)_, which the terminal host
  keeps as the browser does (`driver.rs` `in_background`): the app's own plugin's
  `submit_under`, the user's switch on for the app (`psicl background`), and a view of the
  app open at a terminal of this run, whose transaction it then is; nobody is asked
  anything for it, and `--yes` does not stand for the switch. What that rule refuses is
  told `host: no view asked for this transaction: ` and which condition failed. What it
  lets through is TOLD TO THE PERSON at that terminal when the network's answer is known
  (`driver.rs` `acted`): psicl's own sentence, and the app's words apart from it; on the
  screen's bars in psicl's colour until the person lets it go, or one line on the error
  stream of a command's run.
  A question (`host.ask`, a chooser), and "Sign this transaction?" or a locked key's
  passphrase that was open when its terminal left, are refused
  with the host's OWN refusal, `needs-user: no-terminal: <sentence>` (the kind
  `needs-user`; `Error::needed()` is none for it; the word is the ONE constant
  `psibase_client_plugin::NO_TERMINAL`, built by `no_terminal(..)` and read by
  `Error::is_no_terminal()`, for the host and for plugins alike; a kind of its own when
  the contract next changes, gofractally/psibase#2382), never `declined`; a presentation is
  answered `needs-user` "no view can be shown now". Nobody-to-ask consumes nothing (no
  question shown, nothing approved or signed, the transaction forgotten whole) and
  leaves the request askable: the same call for a terminal that is there is asked there.
  _Told to every terminal:_ a plugin's events (each terminal's views of the app, and its notice),
  a module that changed on the network (each starts its own view again), a replaced key,
  a decision made (`host.dismiss`: the request leaves each one's queue, and one that shows a
  view for it leaves that view), and the
  home's session changed by another process (the whole-screen notice; each goes on when
  its own person presses Enter). _A terminal that leaves_ takes its open questions (they
  are refused as nobody's, `no-terminal`: its person did not say no), what it lent (its
  passphrase, what it lent of the passphrases psicl keeps), its undecided presentations and its views with it; the others go on.
  _A terminal that signs out or in as another_ ends with that; the process was that
  session's, takes no terminal with other settings meanwhile, and ends with its last
  terminal (the others are told by the home's session, as above) with no grace. _Still
  the process's, not a terminal's:_ the pause of WAITS while a question is open (ANY
  terminal's open question stops the time a module has to answer another, 120 s, and the
  fuel app's 8 s; these are the only deadlines the pause moves), and the vault's unlocked
  key (once a passphrase has unlocked it, the key is unlocked for the user, as with one
  terminal). _Never paused, by any terminal's question:_ what EXPIRES. The one expiry on
  the broker's clock, a request held for a decision in a presented view (30 minutes, with
  the requests it was made for), is not moved by `Broker::expire`'s pause, and the host
  tells the broker the time also while a question is open; the others never were on that
  clock (a plugin's own request lifetimes read the system's time; the sign-in link's
  countdown; a transaction's expiration). _A terminal's own, carried with it and in no
  variable of the process:_ whether a browser is opened for its sign-in (from its hello
  to its sign-in screen), what its sign-in came to (the app to open next, the passphrase
  to keep), and what it lent of the passphrases psicl keeps (tried for its own
  transaction and on its own sign-in screen only; every terminal of the user lends from
  the same store, so "the other terminal is asked" holds only for typed passphrases). NOT built: `psicl call` / `psicl session`
  attaching (stage 2d); the tests with two real terminals beyond `wallet_test.py` C18's
  (one is asked, the other is not and its passphrase signs nothing) and `pty_test.py` P1's
  second terminal (stage 2c: a permission given in A shown on B's open screen, a question
  raised in A not answerable from B through real keys, the process killed under two).
  Unit tests: `views.rs` (9, a real broker and fake modules), `driver.rs` (a driver
  with two terminals: whose question, nobody's, a terminal that leaves, `--yes`, the
  screen, events, the floor, the clock, a psicl with a broker of its own unchanged; and
  nobody-to-ask as the host's own refusal, consuming nothing, askable again; an expiry
  passing while another terminal sits at a question, a wait not), `brokerd.rs` (two
  hellos that differ in the browser setting, down to each one's sign-in screen; what a
  terminal lent gone when it detaches from a live driver), `psibase_broker` (the pause
  moves waits and never what is held). `pty_test.py` P10: two real terminals of one
  process, with and without `--no-browser`.

## Private processes

- Two `psicl` of one user AT ONCE in their own processes (`--private`, a guest) are still two brokers; they share only the plugins' persistent tables
  (a file, written whole under a lock). What was built
  toward one broker per user before stage 1 (step A): the first attended `psicl` of a user on a home holds that user's
  lock (`<home>/<chain>/<user>/broker.lock`, held while its session lasts; `psicl call`
  and `psicl session` take none); a second says on its title bar that it is a second,
  separate view (a broker and plugin instances of its own: what one writes to a
  persistent table the other's plugin reads next, but an open screen is not told; seen
  with two processes: a permission given in one did not appear on the other's open
  Permissions screen, nor when that screen was left and entered again in the same run);
  and when another process signs the home out, or in, an attended `psicl` says so on the
  whole screen in its own colour ("this home is now signed in as bob (changed in another
  terminal)") and waits for Enter: no key reaches a view, a question or a command
  meanwhile, and what was open is discarded with the session, never carried over to the
  other user. Two such processes still each ask their own fuel plugin before signing
  (not observed side by side); that ends with the one broker.
