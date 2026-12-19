# Sending in the background: an app sends its own transactions with no press, only where the person switched that on

The owner's ruling: "The user can authorize an app to do background transactions, off by
default; the exchange can ask." The first use: the exchange sends an order's cancel at its
expiry, or a stop when its price is reached, with nobody pressing at that moment.

The first two sections are the CONTRACT. The rest is where it lives, what Home's builder
needs, how the terminal host keeps it, and what is not built.

## The calls

```rust
// rust/psibase_client_plugin/src/host.rs, trait Api = "host"
fn background() -> bool;                      // host::background()
fn background_ask(reason: String) -> bool;    // host::background_ask(reason)
fn wake_at(unix_seconds: u64);                // host::wake_at(unix_seconds)

pub const BACKGROUND_REASON_MAX: usize = 160; // characters of `reason`
pub const BACKGROUND_WORDS_MAX: usize = 120;  // characters of `submit_under`'s words

// and the one that sends (it was there):
tx.submit_under(words)                        // Transaction::submit_under(permission)
```

A host that does not have them answers "no such method" (`is_unknown_method`): a plugin
written for a newer host can tell.

- **`background()`**: whether the person's switch is ON for the asking plugin's own app,
  for who is signed in, on this device. Nobody is asked. False where it is off, was never
  asked, nobody is signed in, or a role is in use. It has a request's time.
- **`background_ask(reason)`**: the app asks the person, ONCE. `reason` is plain words of
  one line, 1 to 160 characters, no control character and none that turns the direction of
  text; it is shown as text, never as markup; one that is not so is refused whole, never
  cut. The call has no time limit of its own (it waits for the person).
  - Taken only inside a call the app's OWN page made of its own plugin, while that call is
    open. From an event, a timer, a wake, or another app's request: refused in words, and
    nobody is asked.
  - Already ON: `true`, no question. Already OFF (the person said "Not now", or switched it
    off): `false`, no question. After a no, only the switch in Home's settings turns it on.
  - Never asked: Home draws the question; "Allow" is kept as ON and answered `true`, "Not
    now" is kept as OFF and answered `false`. Closed with nothing pressed: `false`, NOTHING
    is kept, and the app may ask again.
  - The question is up while the page's call it was asked in is open. When that call ends
    (a request has two minutes) the question is over, nothing is kept, and the plugin's
    call fails: "background_ask: the call this was asked in ended before the person
    answered".
  - A page at its own address (not in Home) has nowhere to put the question: refused,
    nothing kept.
- **`wake_at(unix_seconds)`**: answered AT that time by the host's clock, never before it;
  a time that has passed, at once. ONE wake: nothing repeats; a plugin that wants another
  asks when this one comes.
  - One wake is pending for an app in a host. A later one replaces it, and the one replaced
    fails: "wake_at: replaced by a later wake".
  - It is kept while a page of the app is open in that host. Asked for with none: refused.
    When the app's last page closes it fails: "wake_at: the last page of <app> closed".
  - It is not tied to the switch: a wake is only a clock. What the plugin sends when it
    comes is judged by the rule below.
  - A time farther off than one timer of a browser reaches (2^31 - 1 ms, about 24.8 days)
    is waited for in steps; every time a timer comes the clock is read again.
- **`submit_under(words)`**, sent by a plugin of its own accord, is what goes in the
  background. `words` say what the transaction is, for a person's eyes and for a log: plain
  words of one line, 1 to 120 characters. Nothing is decided by them; they must be there.
  **It buys no fuel.** It runs on the fuel the account has; where a refill would be needed
  it is refused, and the plugin is told: `host: no page asked for this transaction: it
  needs fuel: a refill is not bought in the background`. The app says so at the person's
  next look.
  A plain `submit` of a plugin's own accord is refused, as it was.

Failures are of kind `host` (`not-signed-in` where nobody is signed in), and every refusal
of a transaction no page asked for begins `host: no page asked for this transaction: ` and
then says WHICH CONDITION FAILED.

## The rule every host keeps

A transaction a page asked for (the broker's `root` names a call that a page made and that
is still open) is as it was in every branch. This rule is only for a transaction with **no
call of a page at its root** (`HostCall.root == 0`: the plugin acted from an event, a
timer or a wake). It was refused whole. Now it is signed, with no question, **only if all
of these hold**, and otherwise refused with the sentence of the one that failed:

On the broker's own fields of the `submit` host call (no plugin can set any of them):

1. `confirm` is false. (A plain `submit` nobody's view asked for comes with `confirm`
   true: refused.)
2. `joined` is empty, and the transaction carries no evidence.
3. `under == app`: the plugin sent it by `submit_under` and built every action itself.
   (The broker sets `under` to the plugin's own app for a `submit_under` that no view of
   the app asked for.)
4. `from == app` and `origin == app`: the app's own plugin, on a chain of requests its own
   plugin started; not something another app's plugin had it do.
5. The words are there: `Broker::permission_of(call.id)` (in the browser,
   `HostCall.permission`) is plain words of 1 to 120 characters.

On what the host knows itself:

6. No role is in use (the host's plugins are not told an account other than the person's).
7. **Step one: a page of the app is open in this host right now.** Not the dock's own
   channel to the app's plugin, and not the terminal page. The transaction is signed
   through that page, as that page's own would be.
8. **The switch is ON** for (this network, the account signed in now, the app), read at
   that moment from the host's own record. Not found is off. Another account's switch is
   not this account's.

On the bytes about to be signed (the check, made again wherever a key is reached):

9. Every action's sender is the account signed in, and the key store has the app entered
   as that account.
10. Every action is the app's OWN service's (a service that names the app as its front
    counts as the app's, as for a page's own transaction).
11. The app is not on the DENYLIST (the account-control services: `accounts`, `staged-tx`,
    `packages`, `transact`, `key-roots`, and any name that begins `auth-`): theirs are sent
    from their own page with the person there, never in the background.
12. Nothing is published with it (no `key-roots` suffix): a key rides what the person is
    doing.
13. **No fuel prefix**: `fuel == 0` (the broker's count of the leading actions it obtained
    from the fuel app's plugin). One with a prefix is refused whole, in the pinned shape or
    not. The host refuses it from that field, before the switch is read or anything is
    prepared or asked of the node; the check refuses it again, before it reads the
    auto-fill setting or the switch. (The broker has by then asked the fuel app's plugin
    whether a refill is needed, as for every transaction; what that plugin added goes
    with the refused transaction, and nothing is bought.)

Why 13: the switch allows the app's own actions. A refill is a transfer of the person's
tokens, and nothing buys one while nobody is there ("no app drains beyond the user
limit", #2531; "unasked signing needs pre-approval"). **This changes when an app has a
fuel budget of its own (#2531):** the prefix is then held to that budget.

The person's "yes" is THE HOST'S OWN RECORD, the switch. It is not the plugin's to say
(unlike a standing permission, which the keeping plugin decides): a plugin that sends with
no page behind it is exactly what the person was asked about, so the answer is kept where
no plugin and no page of an app can write, and it is read each time.

The browser's sentences, after `host: no page asked for this transaction: ` (the text is
as written here; `<app>`, `<origin>` and `<user>` are the names):

| condition | sentence |
|---|---|
| 1 | <app>'s plugin sent it with `submit`, which would have the person asked: in the background a plugin sends with `submit_under`, with words that say what it is |
| 2 | a transaction several apps' plugins built is not sent in the background |
| 2 | a transaction with evidence is not sent in the background |
| 3 | it is not <app>'s own plugin's alone: in the background a plugin sends its own service's actions, with `submit_under` |
| 4 | <origin> started this: in the background an app sends only what its own plugin started |
| 5 | the words it is sent under: no words (or: more than 120 characters; or: not plain text (one line, no control characters)) |
| 6 | nothing is sent in the background while a role is in use |
| 7 | no page of <app> is open |
| 8 | "May send in the background" is not switched on for <app> as <user> on this device |
| 10 | an action of another service is not sent in the background for <app> |
| 11 | an action of <app> is sent from its own page with the person there, never in the background |
| 12 | a publication rides a transaction the person is making, never one sent in the background |
| 13 | it needs fuel: a refill is not bought in the background |

A transaction whose page's call has CLOSED since (`root` not 0) is not this case: it is
refused as before.

## Where it is, in the browser

- `ui/src/host/host.ts`: `submit` (`inBackground`, `switchedOn`), `background`,
  `backgroundAsk`, `backgroundAnswered`, `wakeAt`. Conditions 1 to 8, and 13.
- `ui/src/host/consent.ts`, branch BACKGROUND of `checkHostTransaction`: conditions 1 to 3
  again and 8 to 13, on the packed transaction. It is made three times, as every branch is:
  by the host, by the `/host.html` frame that signs (`frame.ts`; it also holds 6 and 7),
  and by the key store's side (`supervisor.ts`, `checkHostSubmit`). Each reads the switch
  itself. The mark that says "no page asked" (`background: { words }`) is the host's; a
  transaction without the mark and with `under == app` is refused as it always was.
- `rust/psibase_broker`: `Broker::permission_of(call)` hands the host the words of a
  `submit_under`, by the call, while that call is open (`wasm.rs`: the `permission` member
  of a `submit` host call). Nothing in the broker decides by them.
- What a page is: the frame says so when it opens the channel (`Channel.page`): the app's
  page at its own address, or a page of the app that Home carries. Never `dock`,
  `dock/<app>` or the terminal page.

## Where the switch is kept

- **Browser:** IndexedDB of the supervisor's origin, database
  `psibase-client-host-background`, store `apps`, key `[chain id, user, app]`, value
  `{ on, reason, at }` (`ui/src/host/background-store.ts`): `reason` is the app's words
  when it asked, `at` the time of the last change in ms. No row: never asked. No
  credential.
- **Kept and removed with the list of outside hosts** (`storage-keys.ts`): signing out
  keeps it; erasing what the host keeps removes it (one app's rows where one app is
  erased). Another account on the same device has its own rows and sees none of these.
- A change is said on the BroadcastChannel of the database's name to the other frames of
  the origin, which is what makes Home's list live. Nothing polls. Every use of the switch
  reads the row itself, so a frame that was not told still decides by the row.
- **Safari:** storage of the framed supervisor is per top-level site (#2376). The switch
  is written and read under Home, where the app's page runs. A page of the app at its own
  address does not see it there: not found is off.
- **clpsi:** the file `<home>/<chain id>/<user>/background.json` (0600), beside
  `outside.json` and written as it is (`rust/clpsi/src/background.rs`): a list of rows,
  one for each app that asked,
  `[{ "app": "exchange1", "on": true, "reason": "…", "at": 1800000000000 }]`. No row: never
  asked. Only `"on": true` is on. Of two rows of one app (a file somebody edited) any that
  is not on wins: a doubled row never allows. A file that is not a list of rows, one row
  that is not a row among them, or a file that cannot be read, is no rows and allows
  nothing. Read at every use. Its writers are the person's answer to the question and
  `clpsi background on|off <app>`, and a write leaves one row for an app (doubled rows
  go, each app with what the rule made of them).

## For Home (its sheet and its settings are not built)

Home's top page talks to the `/host.html` frame it holds, in the envelope of its `call`,
as for the outside hosts (`ui/src/host/background-dock.ts`; the frame answers ONLY the
dock's top page).

**The question.** When an app's page in Home has its plugin call `background_ask` and the
app was never asked, the host sends on THAT PAGE's channel:

```ts
{ kind: "dock-background-ask",  session, ask, app, reason }   // draw the question; `ask` is its number
{ kind: "dock-background-over", session, ask }                // it is over (the call ended): take it down
```

`reason` is plain text of at most 160 characters: show it as text. Home answers with the
first action below, on the same channel.

| action | Home sends (beside `type: "CLIENT_PLUGIN_REQUEST"`, `channel`, `action`) | answered |
|---|---|---|
| `background-answer` | on the asking page's channel: `{ id, ask, answer, shown_ms }`, `answer` one of `"allow"`, `"not-now"`, `"undecided"` (closed, nothing pressed) | `{ id, ok: true }` |
| `background-list` | on the channel `dock`: `{ id, live? }` | `{ id, ok: true, apps: [{ app, on, reason, at }] }`: the apps that asked, of who is signed in, by name. With `live: true` the same message with the same `id` comes again after every change, until `background-unwatch` or another live list |
| `background-unwatch` | on `dock`: `{ id }` (the live list's `id`) | `{ id, ok: true }` |
| `background-set` | on `dock`: `{ id, app, on }` | `{ id, ok: true }` |

A refusal is `{ id, ok: false, why }` and nothing changed:

| `why` | the check |
|---|---|
| `not-the-dock` | the message's origin is `home.<network>` in this frame's scheme and port, AND its window is this frame's parent, AND that parent is the top window; and, for a list, an unwatch and a set, the channel is `dock` |
| `not-signed-in` | who Home is entered as, read by the frame at each message and at each change it tells; never from a message |
| `not-an-answer` | `ask` is not a whole number, `answer` not one of the three, or `shown_ms` not a number |
| `too-soon` | "allow" with `shown_ms` under 1200 |
| `not-a-page` | the channel is not a page of an app that Home carries to this frame |
| `not-an-app` | `app` is not an account's name, or `on` is not true or false |
| `not-asked` | the app has no row: Home turns the switch of an app that asked, and of no other |
| `unavailable` | the browser refused the storage |

An answer to a question that is over changes nothing (and is answered `ok`: which question
is up is the host's to know).

**Until Home's sheet is there**, Home drops `dock-background-ask` (it does not know the
kind): a never-asked `background_ask` from a page in Home waits out its page's call and
fails with "the call this was asked in ended before the person answered", and nothing is
kept. The switch can be set as below.

**The press is Home's word**, as for the outside hosts and for the same reason
(OUTSIDE-HOSTS.md, "What it takes on the dock's word"): the supervisor's frame cannot see
a press made in the page above it.

## For a developer or a test now

In the `/host.html` frame (the console with that frame chosen; a test's script evaluated
in it):

```ts
backgroundSends.list(user): Promise<{ app, on, reason, at }[]>
backgroundSends.set(user, app, on: boolean, reason?: string): Promise<void>
```

A page of an app is another origin and cannot reach the object; a plugin is a wasm module
with no objects; no host call writes the switch.

A row written so before the app asks is the answer: `background_ask` is then answered
from it, with no question. To ANSWER a question that is up, a test posts
`background-answer` (above) from Home's top page to the frame it holds; that needs no
sheet.

## In the terminal host

`rust/clpsi` keeps the same rule and has the three calls: `src/background.rs` (the limits,
the one test of plain words, the switch) and `src/driver.rs` (`in_background`, `submit`,
`approved`, `push`; the calls in `plugin_call`; `background_over`). Where the browser has
a PAGE and its CALL, a terminal has a VIEW and its REQUEST, and its sentences say so: a
refusal of a transaction no view asked for begins `host: no view asked for this
transaction: ` and goes on with the sentence of the table above.

- **The rule** is read from the broker's fields as named: `call.root == 0`,
  `call.confirm`, `call.joined`, `call.under`, `call.from`, `call.app`, `call.origin`,
  `call.fuel`, `broker.permission_of(call.id)`; evidence as `submit` is handed it. The
  conditions are looked at in the order 1, 2, 3, 4, 13, 5, 7, 8, 11, 10, before anything
  is packed.
- **Condition 7 is a view of the app open at a terminal of this run.** In a broker
  process: a terminal that is attached and has the app's view running, by the process's
  own record. In a clpsi with a broker of its own (a script: `clpsi <app> <command>`,
  `clpsi call`, `clpsi session`; or a screen that is no terminal of a broker process): its
  one terminal, where the app's view is open, or where the run's own command stands in for
  the app's view (a script is the person's own command for that app, for as long as it
  runs).
- **The transaction is that terminal's** (the first that has the view). The passphrase its
  person gave beforehand, or lent, opens a locked key as for its own transaction; another
  terminal's does not. Nobody is asked for one: a key that stays locked refuses it, "the
  key is locked: its passphrase is not asked for in the background".
- **Conditions 7 and 8 are looked at again where the key is reached**, since the chain's
  head may have been fetched in between.
- **`--yes` changes nothing.** The switch alone decides, at a terminal or in a script.
- **Nobody signed in:** "nobody is signed in".
- Conditions 6, 9 and 12 hold by themselves: clpsi has no role in use, makes every
  action's sender the account signed in and signs with that account's one key, and
  publishes nothing with a transaction.
- **`background_ask`** is taken only inside a request the app's own view made that is
  still open. A row answers it, on or off, with no question. Never asked: clpsi's own
  question at the terminal whose view asked, with the reason as text:

  ```
  clpsi asks, for the app exchange1
  Allow exchange1 to send in the background?
  exchange1 says: Cancel your orders when they expire
  It then sends its own transactions with no press from you, while it is open here.
  Allow / Not now
  ```

  "Allow" and "Not now" are kept; closed with neither, nothing is kept and the answer is
  no. A second ask while it is up waits for the same answer. The question is over, and the
  call fails with "background_ask: the request this was asked in ended before the person
  answered", when that request ends, when the terminal leaves, or when the plugin no
  longer waits for the call. A request's time is not counted while a question of clpsi is
  open, so it is not the two minutes that end it here.
- **A run nobody sits at** (a script, or a terminal opened with `--yes`) is not asked:
  "background_ask: nobody is here to be asked: open <app> at a terminal to be asked", and
  nothing is kept. A row that is there answers it as anywhere.
- **`wake_at`** is a timer of the run for what is left on its clock, and the clock is read
  again when it comes. One per app; kept while a view of the app is open ("wake_at: a wake
  is kept while a view of <app> is open: none is"; "wake_at: the last view of <app>
  closed").
- **The switches are seen and changed with a command** (clpsi's screen has no settings
  view):

  ```
  clpsi background              the apps that asked, and what each said it is for
  clpsi background on <app>     only for an app that asked
  clpsi background off <app>
  ```

## Not built

- Home's sheet for the question, and Home's settings with the switches.
- A settings view in clpsi's screen (the command is there).
- **Step two:** Home starting the plugins of the switched-on apps at sign-in, so that an
  app sends with no page of it open. It comes after a fuel budget for each app (#2531);
  until then condition 7 holds, and a wake ends with the app's last page.
- A fuel budget for an app (#2531). Until it is there a background transaction buys no
  fuel (condition 13), and there is no limit of count on what an app sends.
- The question for a page at its own address.
- In a clpsi with a broker of its own, the end of a question with the view's request: that
  process keeps no record of its views' requests beside the broker's, so there the
  question ends with the plugin's call or the terminal.

## Tests

`ui/src/host/`: `background-store.test.ts` (the rows; sign-out, erase, another account),
`consent-background.test.ts` (the check's branch), `host-background.test.ts` (the host:
the send rule, `background`, `background_ask`, `wake_at`), `background-dock.test.ts` (the
four actions), `remote-background.test.ts` and `frame-background.test.ts` (the shared
worker's wire and the frame), `host-submit.test.ts` (the key store's side), and
`live-wasm.test.ts` (the three calls and a background transaction through the real
`supervisor.wasm` and a real plugin). `rust/psibase_client_plugin/tests/background.rs`
(the plugin's side of the calls), `rust/psibase_broker` (`permission_of`).

The terminal host, in `rust/clpsi` (`cargo test -p clpsi`): `src/background.rs` `tests`
(the limits and the refusal's words, plain words, the rows, the file), `src/driver.rs`
`tests` from `a_transaction_no_view_asked_for_is_sent_in_the_background_…` to
`a_wake_comes_by_the_runs_own_clock_…` (the send rule condition by condition, `background`,
`background_ask`, `wake_at`: the cases of `host-background.test.ts` that a terminal has,
on a driver with a real broker, fake modules, and a key store and a home of the test's
own), and `src/main.rs` `clpsi_background_shows_the_apps_that_asked_and_switches_only_those`
(the command).

NOT tested: a browser (real windows, IndexedDB, BroadcastChannel; the store runs on an
in-memory IndexedDB in the tests), Safari, Home's side, a node. Of the terminal host: a
real terminal and screen, a real plugin module (the tests' plugins are fakes that say
what a plugin would), and that `clpsi <app> <command>`, `call` and `session` stand in for
the app's view (`reflect.rs`, two lines, which need a plugin from a node).

## Open

- Whether the question should hold the page's call open for as long as the sheet is up
  (built: it ends with the call, after a request's two minutes).
- The switch across several devices (the supervisor's shared bucket, when device sync is
  there), and on Safari across sites.
