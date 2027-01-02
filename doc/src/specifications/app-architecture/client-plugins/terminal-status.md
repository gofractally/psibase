# Terminal implementation

[Client plugins](../client-plugins.md) / [What is built](status.md)

The terminal is `rust/psicl`. Its `Command` enum in `src/main.rs` includes `open`,
`login`, `logout`, `whoami`, `send`, `sign-in`, `key`, `call`, `session`, `describe`,
`apps`, `vault` and `broker`. The shared process has its own
[implementation and test record](process.md).

## Shell and sign-in

- `psicl` as a shell: a home screen of the apps that have a terminal view, apps live in the
  background, a notice on the frame, `psicl apps`, switching account (a new session).
- The vault as its own domain: `rust/psibase_vault` is `vault.wasm` (no imports), run by a
  separate process (`psicl vault serve`) behind a unix socket; no module can address it; a
  plugin's transaction reaches it as a digest the broker released (`Broker::sign`).

- The landing page as an app: `packages/user/Www/client-plugin` and `cli-view`; `card()` in
  the tokens and profiles client plugins; `psicl` with no app opens `www`, F1 comes
  back to it, Enter on a card opens the app; the head block ticks with nobody signed in. The
  host's sign-in screen (`rust/psicl/src/signin.rs`): an account whose key is in the vault
  (the passphrase asked by the host), or an account name and a key file; a key that is not
  the account's, or an account that does not exist, is said in words. Signing in through the browser, the terminal's
  half (the first entry of that screen; [the hand-off](handoff.md) is its specification): the one-time key, the link and the checksum code,
  the listener on 127.0.0.1 for the page's form POST, the paste as a fallback only, the
  checks, the key into the vault, "this account's key was replaced; sign in again" when the
  node no longer takes the terminal's key; with a stand-in for the page
  (`rust/psicl/tests/cli_login_page.py`) and a test mode of the real listener for the page's
  own tests (`psicl sign-in --test-key`). The vault serves `/cli-login.html`;
  `packages/user/Vault/ui/src/cli-login/page.ts` handles approval. The supervisor's
  address redirects there. The [conformance tests](conformance.md) cover the hand-off.
  Accounts can only be created in the browser with a passkey. Where a chain's `www` has no client plugin
  and terminal view yet, psicl shows its own list of apps as before.
- A caller's wait while a presentation is open: held, as described in [Asking the user](permissions.md).
- A terminal's queue of presentations has a most: an app has at most 64 queued at one terminal
  (`MOST_QUEUED` in `rust/psicl/src/driver.rs`). One more is not queued: it is ended undecided, as
  where no view can be shown (its plugin's `present` is refused in those words, and a caller that
  waited for it is answered with the plugin's refusal as it was), and nothing that is queued is
  pushed out. The most is per app and terminal: with a most for the terminal alone, one app that
  fills it would have every other app's presentation refused there. It counts what is queued now:
  what the terminal took, and what was ended, makes room. A request that is presented again while
  it is queued is queued once.
- A request of an app has one record in the broker, whichever terminal's view asked for it and
  however many callers wait for it. Ended with nothing decided at one terminal of a broker
  process (its person left the view or pressed the home key there, the view could not be shown,
  the terminal left, or the plugin's `present` was refused), it is over at every terminal of that
  process (`Driver::presentation_undecided` in `rust/psicl/src/driver.rs`): each caller that
  waited is answered with the plugin's refusal as it was, the request leaves every terminal's
  queue, and a terminal that shows the app's view for it goes back to where its person was. It
  is not remembered there as one that person left. Presented anew, it is shown as any other.
  A request whose decision is made (its plugin's `dismiss`) is over at every terminal by the
  same rule (`Driver::presentation_over`). A request that is over is not brought up: one that
  ended while it was queued, or after a terminal's turn took it and before it was shown, is
  passed over, and the view the person is in for another request stays.

- The vault takes both curves the chain's signature service accepts: P-256 (PEM) and secp256k1
  (PEM or WIF), keeping a secp256k1 public key's point in the form the key says; `psicl key
import` / `export [--pem|--wif]`. Signing in is signed through the broker like everything
  else (`Broker::sign_in`: for the broker's user, once).

- The way home and pointing (see [navigation](terminal.md)): the client's home key with a way back,
  Esc as the view's "back" with the client leaving a view that ignores it, the bar's own
  regions, and hit regions in a frame (the wallet's tabs, the landing page's cards).

- An app whose plugin holds no subscription is not said to be "connecting": the title bar
  says nothing of a connection until one is opened. The landing page lists a candidate app
  only where its modules exist (a candidate without modules is not listed).

## Files and commands

- **The user's own files, in the terminal** (gofractally/psibase#2430; see [files and commands](files.md)): the six host services (`pick_files`, `file_info`,
  `read_file`, `save_file`, `write_file`, `finish_file`) in the runtime
  (`psibase_client_plugin/src/host.rs`) and in psicl (`driver.rs`; the rule and the chooser
  in `files.rs`), the chooser as a question of the terminal whose view asked (`tui.rs`,
  `screen.rs`), and `psicl <app> <command> <file>…` (`reflect.rs`, `command.rs`). The first
  app on them is `ipfs`: its plugin's `api::local` (`choose`, `send_chosen`, `keep`, `work`,
  the commands `ls`, `upload`, `publish`, `download`) and its terminal view
  (`packages/user/Ipfs/cli-view`, installed as `/cli/cli.wasm`). Tests: `files::tests` (the
  chooser's keys, completion, marking; the rule) and three in `driver::tests` (a number that
  was not given, another app's, a request another app's view started, nobody at a screen,
  files named on the command line), `tui::tests` (the chooser on a terminal: psicl's bar,
  every key its own), `reflect::tests` (a command line), the plugin with a
  played host (`Ipfs/client-plugin/tests/files.rs`: a file of 5 MiB read in pieces, stored
  and kept again byte for byte) and the view (`Ipfs/cli-view/tests/screen.rs`). `packages/user/Ipfs/live/terminal.py` is
  the same against a node (a real psicl: sign in, upload, list, download and compare,
  publish, unpin, and the view with keys); it was written but not yet run. On an attached
  terminal the broker process draws the chooser from the terminal's starting directory.
  Gaps: [browser support](files.md), saving a whole folder and a clipboard.

## Subscriptions, upgrades and block tracking

- A subscription the node refuses, or whose answer the plugin cannot read, is no longer waited
  on forever: the plugin's sync state says `failed` with the node's word, reads that waited
  for the first answer fail with the kind `refused`, the plugin asks again at once and the
  HOST holds an app's next subscription back after one came to nothing. The browser host
  and the terminal host (`psicl`) follow ONE rule in this, WITH THE DIFFERENCES NAMED BELOW,
  and neither sets a timer that passes a HELD subscription on: a subscription that failed
  is not asked for again because time passed. (Two clocks of the terminal host still ask
  the node for a subscription, and a hold stops neither: one whose answer was of a block
  below the session's floor, which is the block of its own last applied transaction or
  `--at-least-block`, is asked for again 300 ms later, up to 34 times; and the event
  socket connects again by itself after a lost connection, on a pause of its own, and
  asks for what was subscribed to meanwhile.) A held subscription's call stays
  open until a person's moment in that app that comes not sooner than the wait (2 s,
  doubling, at most a minute). A moment in the browser: a page of the app connects, calls
  its plugin, opens a live query on it, or comes to the front. A moment in the terminal:
  the app's view is opened or brought to the front (whoever caused that: the person, a
  question a plugin presents in that view, the way home when a view said it is done); a
  key is passed to it, or the pointer is (a press, its release, each notch of the wheel);
  or a command calls the app's plugin. What the terminal says of itself (its size, a
  tick) and every other call of a plugin's or a view's are none, and the wait bounds what
  any of these causes. A moment of another
  app passes nothing on, except for an app that has no page and no dock channel of its own
  in that host (in the terminal: no view at any terminal, and no command of the run in its
  view's place; its plugin runs because another app's plugin addressed it): a moment of any
  page or view there is taken for it. One let go of before any answer, and one the node
  ended, count nothing. WHICH of the app's next subscriptions a host holds:
  after one the node refused, one whose query could not be made ready, and a guest's, every
  one, whatever it asks. After one its plugin let go of within a second of its FIRST answer, only
  THE SAME QUERY asked again (the request as the plugin made it, content type and body,
  compared exactly): that answer was of no use to the plugin, and the same question would
  get the same. A DIFFERENT query is passed on at once and is no failure: a plugin that
  keeps one subscription for all it follows opens it anew, wider, each time a view asks for
  one more part, and lets go of the one before, answered a moment ago and of use. So that a
  plugin which changes its query in every turn does not ask the node in every turn, the
  eighth short-lived one in a row (`SHORT_ROW`) holds the app's next ones whatever they
  ask. WHAT ENDS the row, and with it the count of those that came to nothing (the two end
  together): the end of the plugin's instance, and otherwise only a subscription of the
  app's that was ANSWERED AFTER the last of them (its first answer, strictly later by the
  host's clock) and kept for a second since that answer, and only while no subscription
  call of the app's is held. The browser host looks at each head (at each one that is
  still followed when its turn comes), when such a one is let go of, and when one ends at
  the socket (the app's newer subscription took its place, or the socket ended it). It
  does NOT look where it ends a subscription for a reason of its own, of which there are
  four, also not where that one was answered after the row and kept: the row and the count
  are not ended there. Two of the four are always counted on top of them, each as one more
  that came to nothing, after which every next one of the app's is held: the node refuses
  one (also one it had answered before), and the account names of an answer cannot be
  loaded (or more of its answers wait for those names than the host lets wait, which ends
  it in the same words). An answer that the query the host compiled cannot read (the
  service has other field definitions than the query was compiled for, or the read of
  the answer fails) goes free ONCE: the schema is forgotten and asked for anew for the
  plugin's next subscription, which is how a service that changed its fields is read
  again. The SECOND such answer of the app's in a row, whatever the query, with no answer
  of the app's read by a query the host compiled in between, is counted like a refusal: a
  new schema did not help.
  The fourth counts nothing: the drop of every subscription at once where what
  the host held of the chain is no longer true (the node's chain is another, or a read is
  answered from far below the block the pages were shown). That drop is made at most once
  in the time the host leaves between two such readings again (`REREAD_EVERY_MS`): within
  that time of the last one the subscriptions stand. Where nothing was counted (the first
  answer that cannot be read, and the drop) the row and the count are as they were:
  whatever they held before is still held, also what the plugin subscribes to again where
  it is among that; where they held nothing (a moment had passed it on already, or there
  was no row and no count) it is asked of the node at once, while the app is under the
  most of its own (below). After all four the person's next moment after the wait passes
  on what is held. One
  that stood before says nothing of what came to nothing after it, neither by an update
  nor by an answer the node gives it again. So the wait is a least time, the count grows
  where the next one comes to nothing too, and a plugin that pauses and subscribes anew is
  held: UNLESS a subscription of its own was answered after them and kept in between, and
  the host looked at it in one of those three ways once it was kept, while no call of the
  app's was held. Then the row and the count ended, and whatever the plugin subscribes to
  next is passed on at once, until one of the app's comes to nothing again or, in the
  browser host, the app is at the most of its own (below); a query that cannot be made
  ready, or that the node refuses, does so in a later
  turn of the host, so every one asked for in the turn before was passed on. So a query
  that keeps coming to nothing beside others that are answered and kept is let through,
  without a person's moment, in at most one such stretch in a kept time (a second): what
  is bounded there is how often the row and the count end; how often the plugin asks in
  between is bounded by the most of its own in the browser host, and is not bounded in the
  terminal host ((18) below). One that was kept (a second since its first
  answer, however lately the node
  answered it again) and does not end them changes nothing when it is let go of: it is not
  counted as short-lived either. One that ends at the socket is never counted as
  short-lived, however soon after its answer.
  A MOST OF ITS OWN bounds what an app's plugin has asked of the node with nobody acting,
  whatever becomes of each subscription. The browser host counts, for each app, the
  subscribe queries it hands to its socket since the person's last moment for that app.
  Each handing counts one when it is made: whether the socket sends it at once, sends it
  when a connection opens, or never sends it because it was replaced or let go of before
  one opened; and whether one that was sent is then kept, refused, let go of, replaced or
  lost with its connection. ONE THING TAKES ONE OFF AGAIN: a subscription whose query was
  sent on no connection is taken off its app's count, by one, where the socket ends its
  subscriptions together: with a connection, with an attempt at one, or at the node's
  notice that the chain switched forks where that comes on a connection that holds the
  queries back (the bare connection the socket makes to a node that said it has no
  place; no connection and no attempt ends there). The count does not go below nought.
  The node was asked nothing for it. So a node that cannot be reached holds no plugin
  that subscribes again once at each attempt that fails, however long it stays so (the
  socket makes its next attempt after a pause of at most 10 s). One is taken off at
  such an end, the one found unsent there: a plugin that hands on more than one at each
  failed attempt, each in the place of the one before, keeps one in its count for each
  replacement, and comes to the figure. Connections that open, are sent the query and
  are lost count, and reach the figure. Nothing is taken off at a replacement or a
  let-go, sent or not, nor for one that was sent on any connection.
  One that is held counts nothing, and a subscription to the head counts nothing. With
  this count of handings at 256 (`MOST_UNATTENDED`; the figure is written once, in
  `rust/psicl/tests/data/hold-figures.json`, for every host that keeps such a count: the
  browser host keeps it and holds its constant to the file by a test; the terminal host
  keeps none) one more is not handed on: the app is held as after a refusal (it is
  counted as one more that came to nothing: the same wait, the same moment), whatever
  its next subscriptions ask. Every moment of the app
  sets the count of handings to nought, inside a wait or not, and nothing else does;
  nothing lowers it but that and the taking off above: not a clock, not a head, not an
  answer, not the end of the plugin's instance. For an app with no page and no dock
  channel of its own in that host, a moment of any page there does so. The host cannot
  tell a person's press from a call that a page makes by itself: each is a moment. So
  the figure bounds a plugin whose page stays silent; an app whose page calls its plugin
  by itself is not bounded by it. What a moment passes on goes through the same gate and
  counts from nought: of more held calls than the figure that many are handed on and the
  rest stay held. The event socket follows ONE query of an app: a newer one is listed,
  and sent where a connection is open, BEFORE the older one's plugin is told that it was
  replaced, so what that plugin asks on hearing it takes the newer one's place in its
  turn, and no two of an app are followed. A plugin that keeps two subscriptions of one
  service up, and asks each again when it is replaced, is held, in the browser host, at
  the most of its own.
  A replacement by a query not yet let go
  of in the row does not lengthen the wait: the same query asked again, and the first hold
  at the bound, wait 2 s. WHILE one is held the browser host SAYS SO, for the plugin is told
  nothing new and its page would go on saying it is live: it tells that app's pages the
  state "not live", with the reason in words (a hold made at the most of its own has words
  of its own: nothing came to nothing there), from the hold until the subscription is passed
  on AND answered, then "live" again; each change once. Not the dock's own channel to the
  app's plugin (there "not live" is a host that lost the network), and not a guest's page;
  and while the socket's own word is not "live", that word is what a page is told.
  The terminal host says it on its own bar, for the app in front: "not live" in the bar's
  corner, and the reason where the view gives no hint of its own, from the hold until
  the subscription is passed on and answered. An app behind says nothing, a guest is told
  nothing of it, and no view is told. The reason there is "updates are on hold: act here
  after a short wait", the terminal's own words: an action inside the wait passes nothing
  on, so the browser host's sentence ("... until your next action here") is not so there.
  THE TWO HOSTS DIFFER in these points, the terminal host first in each.
  (1) An answer it cannot read with what it compiled the query with is one that came to
  nothing, the first such answer too, and holds every next one; the browser host lets the
  first such answer of an app's go free and counts the second in a row like a refusal, as
  said above. Both fail that call with the kind `refused` and forget the schema.
  (2) A subscription that ends because the network no longer takes the sign-in it went
  with is one that came to nothing; one the browser host's socket ended counts nothing.
  (3) No step loads account names for a subscription's answer; the browser host counts one
  whose account names could not be loaded as one that came to nothing.
  (4) A query that "could not be made ready" is one for which the request for its
  service's door ended with no answer while its plugin still waited for it, and a question
  about its service's schema (which is read, not subscribed to) is failed and counts
  nothing; in the browser host a schema that could not be asked for fails nothing (the
  query goes on as text), and the one query its compile step fails, and counts, is a
  question about that schema. In both, text the schema held lacks goes on as text.
  (5) A guest's subscription is failed at once and counted only where the client holds a
  token of the node's; in the browser host whenever nobody is signed in.
  (6) Where a plugin's instance ends and a new one is started (its module changed), the
  app's row and count stay, so the new instance's subscriptions are held where the last
  failure was not yet followed by a moment that passed on, and what was held for the old
  instance stays until such a moment, where it is dropped (nobody waits for it: it is not
  said, and it counts for nothing); the browser host drops the row, the count, what was
  held and what was passed on with the instance.
  (7) A view's own call is no moment; in the browser host a page's own call of its plugin
  is one, for that host cannot see a press.
  (8) A moment moves no socket (a socket closed for the sign-in is moved when a
  subscription is given to it, and when one to the chain's head is made; where a sign-in
  of the account's that its connection waited for could not be made, such a subscription
  begins no further one, and what it asks for is told, until a moment in any app that
  comes not sooner than a wait of 2 s, doubling with each that could not be made, at most
  a minute); a moment in the browser host also has its event socket ask again where the
  node had no place for it.
  (9) The bar says a hold only while the event socket's word is "live", so nothing is said
  of one before there is a socket; the browser host tells the app's pages "not live" then
  too.
  (10) One that was passed on is said until an answer that can be read comes, or its call
  is over; in the browser host until any answer to its call, or its let-go.
  (11) Whether a subscription is held is asked when its call arrives and again when it
  comes back with its service's door; in the browser host before its query is compiled
  and again before it is sent.
  (12) An answer of a block below the session's floor is asked for again on a clock, as
  said above, and given as it is after the last asking; the browser host waits for the
  head BEFORE it sends the query (on a timer too), and sends it once.
  (13) Answers are handed to a plugin as they come, and none is handed over later. What
  goes between the modules and the host is carried at most the broker's `MAX_IN_A_PASS`
  turns at a time. Where a step's run carried anything the step is over with it, also
  where the run left no work: the host's own loop has its turn (a key, a terminal that
  leaves, the event socket and a timer are taken; each attached terminal's own turn
  carries one run more at the least, and more where it ends or shows a presentation).
  Where the run left work, the next step's run goes on with it at once, with no pause:
  nothing is refused, ended or told, and a chain longer than a run arrives whole and in
  order. Where a run that a terminal's own turn carried
  brought anything, the next step waits for nothing either (`App::carried` in
  `rust/psicl/src/tui.rs`): every terminal then has a turn and acts on what that run
  brought, also a terminal whose turn was before. So too after a pass of a broker process
  in which a terminal's session ended (`serve_on` in `rust/psicl/src/brokerd.rs`): the
  terminals that stay have a turn for what its leaving brought. And a turn in which a
  terminal ended a request undecided counts as one whose run brought something, also
  where no caller waited for that request (`App::undecided`). That is one step: after
  turns that carried nothing the step waits as before. Past 200 with no turn in between,
  the browser host hands each further one over 50 ms later.
  (14) It asks in the same three ways whether a subscription ends the row and the count
  (`Driver::ends_the_record`), but at a head it asks every one it follows before any
  plugin hears of that head; the browser host asks each when its turn comes, after the
  plugins before it heard of that head and if it is still followed then.
  (15) Each question of a let-go (whether it ends them, whether it was kept, when the
  row's entry is made) reads the clock; in the browser host one reading judges all three.
  (16) With two calls held, a moment passes both on before the socket's word of the first
  is heard, so where the first takes the place of one that was answered after the row and
  kept, the row and the count end; in the browser host the first's query goes to the
  socket in the moment's own turn where nothing is left to make ready for it, the second
  is still held when that one ends, and they stay.
  (17) A subscription its plugin let go of while it was made ready counts nothing,
  whatever the request for its service's door comes to: only one whose plugin still waits
  is counted; the browser host counts its compile step's failure whether or not anybody
  still waits for that call.
  (18) It keeps NO MOST OF ITS OWN: nothing there counts what a plugin asked of the node
  with nobody acting, an app is held only by its row and its count, and nothing said
  above of that most, of its figure and of a hold made at it is so there. Where the row
  and the count ended, whatever the plugin subscribes to next is passed on at once,
  however often, until one of the app's comes to nothing again: what is bounded is how
  often the row and the count end, not how often the plugin asks in between. The browser
  host counts what it hands to its socket and holds the app at the figure, as said above.
  THE TERMINAL HOST'S EVENT SOCKET TOO LETS A NEWER SUBSCRIPTION TAKE THE PLACE OF THE
  OLDER ONE OF ITS SERVICE, as said above of the browser host's, wherever it lists one (a
  connection open, the pause before the next one, the wait for a sign-in after the node
  closed a connection for it): in both hosts the older one's call is failed in the words
  `replaced by a newer subscription`, and it is not one that came to nothing. So a held
  subscription that a moment passes on takes the place of the one that stood, and where
  that one was answered after the row and kept, the row and the count end there: the
  person asked for it, and the wait does not double on that road. And in the terminal a
  subscription comes to nothing BESIDE one of its service that stands only where it was
  never sent: the request for its door failed.
  A COMMAND IN A VIEW'S PLACE (`psicl <app> <command>`, `psicl call`, a line of `psicl
  session`, and `psicl send` to another network, which calls the plugin of the app that
  carries it there: `reflect::Plugin::call`) has no bar to say "not live" on. Where it
  waits for its plugin, a subscription THAT IS ITS OWN is held whose plugin still waits
  for it, and NOTHING IS ON ITS WAY (`Driver::not_live`), it ends at once as failed, a
  failure of the kind `not-live`, in fixed words: which apps' updates are on hold, that
  the command has no answer, and WHO ASKS AGAIN, which is not the same in the two places
  the words show. A run of one command ends there, and what holds the subscription ends
  with the run: the words say that this run does not ask again and that a new run asks
  again at once, and name no wait. In a session the hold stands for the commands after
  it: the words name what is left of the wait then, in whole seconds rounded up ("a
  command sent in 2 seconds or later asks again"), and where nothing is left, that the
  next command asks again. WHERE NOBODY IS SIGNED IN and the node knows the client as a
  guest, the words say neither: they say that nobody is signed in, that the apps' updates
  are not followed, and that signing in comes first. ITS OWN is a held subscription that was
  made for the command's request (that request is at the root of its call, whichever app's
  plugin made it), and one of the app the command was sent to (made for that request or of
  the plugin's own accord). Another app's held subscription that was not made for the
  command's request neither ends the command nor is named in its words: the command waits
  as it does where nothing is held. WHAT IS KNOWN OF THE TRANSACTIONS THAT WERE SENT WHILE
  THE COMMAND RAN is said after those words, each where it is so: that one the command
  sent was applied; that one a plugin sent of its own accord was (no view's request is at
  the root of its call: it is not called the command's); that the outcome of one is not
  known. HOW MANY WENT IS SAID WHERE IT WAS MORE THAN ONE: "the transaction this command
  sent" only where it sent one, and otherwise how many of those it sent were applied; of
  an app's own accord and of unknown outcomes, how many. A run's own lines say the same
  after the block, and a run that ended at the hold does not say an unknown outcome again
  that its words said. A transaction another view's request sent is none of the
  command's and is said in neither. ONE VALUE (`Driver::known`) gives those sentences and, WHATEVER THE FAILURE WAS
  (the end at the hold, the plugin's own failure, the request's time), a failed run's exit
  status (1: none is known to be applied and no outcome is unknown; 3: one was applied,
  and its block is said and written down as after a success; 4: none is known to be
  applied and the outcome of one is not known) and what a session's `error` line of a
  `call` says beside `error` (`"transaction":"applied","block":N`, or
  `"transaction":"unknown-outcome"`). In a session each `call` line is a command of its
  own: a transaction that was sent before the line began, or after it ended, is not said
  of it, whenever it is applied. `psicl send` ENDS BY THAT VALUE TOO, read from the driver
  of the network it leaves from: a send that fails ends 1, 3 or 4 by it and its run says
  the same lines, also after "Sent …" where the transfer was not delivered on the other
  network although an account is signed in there, or its number could not be read, or
  nobody is signed in there and no link could be made for it (3: the send was applied);
  where the delivery's call was refused on the other network, its line
  goes by what the driver THERE knows of the transactions sent there meanwhile: "It was
  not received on …" only where none is known to be applied and no outcome is unknown
  ("No answer came on …, so it waits there." where that call ended at the hold), and that
  it is not known whether the transfer was received wherever one was applied there or an
  outcome is unknown (3 on each); a refusal of the send itself is said after "Nothing was
  sent: " only where that value holds nothing applied and no outcome that is not known;
  and no send writes a block down, as one that comes to its end writes none (it arrived;
  or nobody is signed in on the other network, psicl said so before it asked, and the
  link is printed: 0). THE HOLD'S WORDS say that a new run asks again, and a new run of a
  send is a second transfer (a view's carry began no run): so they are NOT IN THE LINE
  where the send itself ended at the hold with a transaction applied or an outcome that
  is not known ("No answer came on this network, so the send was not finished from here.",
  and the run says the unknown outcome
  as after any other failure: 3, or 4 where none is applied), nor where a call the
  delivery makes ended there (before its own: "No answer came on this network, so it
  waits on …." of the network it leaves from, "No answer came on …, so it waits there."
  of the other; its own: as said above). They are shown with `--details`, and go to the
  developer's log where a view asked. A send that ended at the hold WITH NOTHING SENT
  says them whole after "Nothing was sent: " (1).
  A command that ends at the hold does not wait for its request's time,
  and nothing is scheduled. ITS REQUEST IS WITHDRAWN BEFORE IT ENDS THERE, as a view's that
  the view lets go of: the broker keeps nothing of it, what still comes for it is dropped,
  and the plugin that served it is told that nobody waits for it (`cancel`), in the same
  turn. ON ITS WAY, and waited for: every call to the host that is open
  and is neither a plugin's own clock (`sleep`, `wake_at`) nor a subscription (a read, a
  transaction, a question, a file); a subscription for which the node is still asked
  something first, and one that was sent and has no answer yet, while its socket stands or
  is being made (the socket says when its pause before the next connection is over; one
  that rests closed for the sign-in counts only while a sign-in is being made); a
  request that waits in the broker for a plugin or for a person's decision; and what the
  modules and the host still have to carry between them where a run of turns ended at its
  most ((13) above): a plugin that asks the host one thing after another, each answered
  at once, has no call open then, and its command is not ended in the middle of that (the
  command looks only where nothing was left to carry). NOT waited
  for: a subscription that is held, and one that was answered. An answer that is there is
  given, whatever is held. `wait <event>` keeps its own limit and words.
  A stream a plugin lets go of is cancelled at the node (`cancel`).

- A running instance learns that its module changed: psicl compares what it started with what
  the app has now (the site's ETag makes that a request without a body when nothing changed;
  the SHA-256 of the bytes decides), every minute; a changed client plugin is started again
  as a new instance that rebuilds from the node, its view is started again, and the frame
  says so. The chain does not yet announce changes to a site's files.

- A transaction is pushed at the level `block` and its outcome told at once (a failure within
  seconds, not when it expires). The node trial-runs a transaction against its last head,
  which can be older than the block whose events the client already has; so psicl pushes
  ONCE, with `after=N` (gofractally/psibase#2368), N the higher of the session's floor (its
  own last applied transaction, `--at-least-block`) and the highest block the event socket
  has told this client of, and the node holds the transaction until its head is at N. N
  never comes from anything a page, a view or a plugin supplies: its only sources are the
  node's own reply to this session's last transaction, the node's event socket, and the
  command line of whoever started psicl. The block a plugin names for a read
  (`host.read_at`) is used for that read and for nothing else. A
  refusal is reported once; the node's "Not tried: …" (401, 409, 413, 429, 503) is reported
  in its words as the host's failure "the node did not try the transaction, so nothing was
  applied"; nothing is sent again. Without an account's session a push names no block.

- Block tags (`stamp`, `host.read`, `Applied.block`), used by Profiles so that it does not
  read again to learn of its own write; `psicl call` prints the applied block and
  takes `--at-least-block`; `card_changed` from the runtime through the broker, and the
  landing page without its timer. NOT the end state: reads still travel by HTTP (stamped);
  they move onto the event socket with the protocol revision that adds the pql body
  (gofractally/psibase#2311). No refused transaction is re-sent: a push names the block it is
  to be tried at or after, and the node holds it until then (#2368). `host.read_at(query, block)`
  is a read of that block or later (the client asks again while the node answers below
  it); a session never reads below the block of its own last applied transaction. No timed
  re-read remains in the wallet: its owned tokens follow the service's `OwnedSet` event (a
  token new to the list is read with `read_at` for the event's block), its list pages past
  the tables and its history take their block from `host.read`'s stamp, and a receipt says
  the block its transaction is in. `www` still keeps the head by a subscription that asks
  no service, and waits 2 s before asking again when that ends.

## Fuel and assembly

- Fuel: tokens' `refuel`, the broker's question to the fuel app's plugin (`top_up`) before a
  transaction is signed, and the failure kind `out-of-fuel`. Which app is asked is the chain's
  answer, and the host names none: a transaction that comes to the fuel step with no answer
  kept has the broker ask the host (`who_bills`), which reads `billingService` of
  `transact`'s query service (`who_bills_of`) and tells the broker the account or nobody
  (`Broker::who_bills_said`), or that it was not said (`Broker::who_bills_not_said`). Where
  the chain names nobody, nobody is asked. Where it could not be read, the transaction goes
  on with nobody asked for fuel, and the next one asks the chain again. The broker keeps the
  first answer for the life of the process that runs it. On a chain with billing an account
  whose fuel is below its threshold has it refilled in the same transaction, whatever app
  the transaction is of. What is put first holds no account-control service's action: where
  the fuel app's plugins added one, none of what they added is put first, the log names the
  service, and the transaction goes on as it was.

- `psicl` assembles and pushes transactions itself (the design gives that to client plugins
  for `transact` and `auth-sig`).
- A refill takes up to what is missing from the user's balance of the billing token, as the
  legacy path does: the transaction it travels with can then find less than it meant to spend.

## Network transfers

- **The terminal client on more than one network** (gofractally/psibase#2449; `rust/psicl/src/networks.rs`,
  `rust/psicl/src/across.rs`; the README's "More than one network"). A home keeps its own session
  and others beside it, by the network's address (`psicl login <account> --network <address>`;
  `whoami` lists all; `logout --network`). `psicl send <amount> <token> to <name@network>
[--from account@network]` sends on one network and receives on the other as the person's own
  account there, in one run; the bridge's terminal view asks the client for the same after its own
  send (the screen request `carry(network, seq, body) -> Carried { arrived, text }` in
  `psibase_client_plugin::term`). No plugin and no view gains a call on another network: psicl
  itself, on the other network, calls only that network's own `bridge` plugin and only its
  `follows` and `receive_given`, after the person said yes once for that network on psicl's own
  question. Nobody signed in there: nothing is tried there, and the person is told, with the link.
  Run live on a pair of networks with no carrier program (`rust/psicl/tests/two_networks_test.py`).
  NOT built: signing in on a second network through the browser (the key comes from
  `psicl key import`); a carry in a browser host (the web page finishes a transfer in the other
  network's own window).
