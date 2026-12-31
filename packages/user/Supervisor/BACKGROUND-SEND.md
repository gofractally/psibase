# Sending in the background: an app sends its own transactions with no press, only where the person switched that on

The owner's ruling: "The user can authorize an app to do background transactions, off by
default; the exchange can ask." The first use: the exchange sends an order's cancel at its
expiry, or a stop when its price is reached, with nobody pressing at that moment.

His second ruling, on the question: "Home has no way to verify what that text is
approving ... so it really is as simple as, 'App would like to submit transactions in the
background for the following purposes: ...', These tasks may consume your fuel, and you
will receive notifications when it takes actions. You may change this setting at anytime
in Home / Settings." So the question is THE HOST'S OWN SENTENCES, with the app's text set
apart as the app's; the setting is called **Background transactions** wherever a person
reads it; and **every transaction sent in the background is told to the person**.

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

- **`background()`**: whether the person's switch ("Background transactions") is ON for
  the asking plugin's own app, for who is signed in, on this device. Nobody is asked. False
  where it is off, was never asked, nobody is signed in, or a role is in use. It has a
  request's time. It answers the switch only: what is then sent is still held to every
  condition of the rule below.
- **`background_ask(reason)`**: the app asks the person, ONCE. `reason` is plain words of
  one line, 1 to 160 characters, no control character and none that turns the direction of
  text; it is shown as text, never as markup; one that is not so is refused whole, never
  cut. The call has no time limit of its own (it waits for the person).
  - **The question is the host's own.** No host can check `reason` against what the plugin
    sends later, so `reason` never words what is approved. The host says, in its own fixed
    sentences: "<App> would like to submit transactions in the background for the
    following purposes:", then `reason`, SET APART AS WHAT THE APP SAYS, then "These may
    use your fuel.", "You will be notified each time it acts." and where the setting is
    changed. An app writes its purposes ("Cancel your orders when they expire"), not a
    question.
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
  **They are what the person is told** when it has been sent ("Every background
  transaction is told", below): exactly as given, as the app's own. An app writes them for
  somebody who reads them later with nothing else beside them.
  **In the terminal it buys no fuel.** Where the broker put a fuel app's actions first,
  the terminal refuses it, and the plugin is told: `host: no view asked for this
  transaction: it needs fuel: a refill is not bought in the background`. The app says so
  at the person's next look. The browser host names no fuel app: nothing is put first
  there.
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

On the broker's own members of the record it hands out for the transaction (the `submit`
host call's one packed `SubmitCall`; no plugin can set any of them, and the words of
condition 5 are the plugin's own):

1. `confirm` is false. (A plain `submit` nobody's view asked for comes with `confirm`
   true: refused.)
2. `joined` is empty, and the transaction carries no evidence.
3. `under == app`: the plugin sent it by `submit_under` and built every action itself.
   (The broker sets `under` to the plugin's own app for a `submit_under` that no view of
   the app asked for.)
4. `from == app` and `origin == app`: the app's own plugin, on a chain of requests its own
   plugin started; not something another app's plugin had it do.
5. The words are there: the record's `permission` (the words
   `Broker::permission_of(call.id)` gives) is plain words of 1 to 120 characters.

On what the host knows itself:

6. No role is in use (the host's plugins are not told an account other than the person's).
7. **Step one: a page of the app is open in this host right now.** Not the dock's own
   channel to the app's plugin, and not the terminal page. The transaction is signed
   through such a page, as that page's own would be (which one: condition 14).
8. **The switch is ON** for (this network, the account signed in now, the app), read at
   that moment from the host's own record. Not found is off. Another account's switch is
   not this account's.
14. **The person can be told of it** (numbered last because it was added last). Telling is
    a condition of sending: where the host has no place to tell the person, the
    transaction is not signed and not sent. In the browser that place is Home: the
    transaction is signed only through **a page of the app that Home carries**, whose
    channel Home's top page opened, and Home's top page is told on that channel. Condition
    7 did not imply this: a page of the app at its own address is "a page of the app", and
    has no Home above it. With the app open at its own address only, it is refused.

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
13. **No fuel prefix, in the terminal**: `fuel == 0` (the broker's count of the leading
    actions it obtained from the fuel app's plugin). One with a prefix is refused whole.
    The terminal refuses it from that field, before the switch is read or anything is
    packed. (The broker has by then asked the fuel app's plugin
    whether a refill is needed, as for every transaction; what that plugin added goes
    with the refused transaction, and nothing is bought.) The browser host names no fuel
    app and takes no such count: there an action of another service, in front or anywhere
    else, is refused by condition 10.

Why 13: the switch allows the app's own actions. A refill is a transfer of the person's
tokens, and nothing buys one while nobody is there ("no app drains beyond the user
limit", #2531; "unasked signing needs pre-approval"). **This changes when an app has a
fuel budget of its own (#2531):** the prefix is then held to that budget.

The person's "yes" is THE HOST'S OWN RECORD, the switch. It is not the plugin's to say
(unlike a standing permission, which the keeping plugin decides): a plugin that sends with
no page behind it is exactly what the person was asked about, so the answer is kept where
no plugin and no page of an app can write, and it is read each time.

### Every background transaction is told

Every transaction a host signs and sends in the background is told to the person, ONCE,
when the network's answer is known: **the app, the time, the fuel it used, whether it was
applied or refused, and the words of `submit_under`**.

- **Applied:** told, as applied.
- **Signed and sent, and not applied:** told, as not applied. That is one the network
  refused, and one whose answer never came. "Sent" is the word of the place that sends:
  the key store's side marks a failure `sent` when a push of that transaction passed its
  door before it failed (the node refused it, could not be reached, or its answer could
  not be read). The text of a failure does not say it: a plugin that fails while the
  transaction is still being made is reported as `chain: ...` too, and nothing left.
- **Refused before it was signed** (any condition above, here or where the key is
  reached): NOT told. Nothing was done.
- **A transaction a page asked for is never told**: the person is there and pressed.
- **How "the answer never came" is bounded, with no timer:** the push waits for its block
  (`wait_for=block`). The node answers when the block is published, at once when the
  trial fails, and ends the wait itself when it cannot keep it; a connection that ends,
  ends it. If whoever was signing goes away meanwhile (the tab's frame, for a host its
  tabs share), the host is told so by the browser and the transaction ends as
  `unknown-outcome`: told as not applied, since no answer will come.
- **`fuel`** is only what the network's answer states. No answer to a push states what
  was billed today, so no figure is given (see "Not built"). Nothing is estimated.
- **The words** are exactly the `submit_under` words. The host adds nothing to them and
  takes nothing away; whoever shows them shows them as the app's own.
- **Who is told:** the person, where the host shows them things. In the browser: Home's
  top page and no other window ("For Home", below).

### The sentences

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
| 8 | "Background transactions" is not switched on for <app> as <user> on this device |
| 10 | an action of another service is not sent in the background for <app> |
| 11 | an action of <app> is sent from its own page with the person there, never in the background |
| 12 | a publication rides a transaction the person is making, never one sent in the background |
| 13, the terminal only | it needs fuel: a refill is not bought in the background |
| 14 | no page of <app> is open in Home, where the person is told of each transaction sent in the background |

A transaction whose page's call has CLOSED since (`root` not 0) is not this case: it is
refused as before.

## Where it is, in the browser

- `ui/src/host/host.ts`: `submit` (`inBackground`, `switchedOn`), `background`,
  `backgroundAsk`, `backgroundAnswered`, `wakeAt`. Conditions 1 to 8, 13 and 14
  (`dockedPage`: the page it is signed through is one Home carries). The telling:
  `toldOf` (once, when what was handed on to be signed settles) and `acted` (the message).
- `ui/src/host/consent.ts`, branch BACKGROUND of `checkHostTransaction`: conditions 1 to 3
  again and 8 to 14, on the packed transaction and on what the caller says of the page
  (14: `shell` is Home's, and not its terminal page). It is made three times, as every
  branch is: by the host, by the `/host.html` frame that signs (`frame.ts`; it also holds
  6 and 7, and of 14 what only it knows: the WINDOW that opened the page's channel is
  Home's top page, this frame's parent at the top), and by the key store's side
  (`supervisor.ts`, `checkHostSubmit`). Each reads the switch itself. The mark that says
  "no page asked" (`background: { words }`) is the host's; a transaction without the mark
  and with `under == app` is refused as it always was.
- **Whether it was sent:** `supervisor.ts` `checkOutgoing` notes that a push of the
  submit passed the door (`hostTx.left`), and `hostSubmit` marks what it then fails with
  (`ui/src/host/failure.ts` `markSent`, `wasSent`: the member `sent: true` on the error).
  The frame hands the failure on as it is; across the shared worker's port it is the
  member `sent` of the message `submitted` (`remote.ts`). The host reads it in
  `background.ts` `leftThisBrowser`.
- **Who hears it:** `frame.ts` `tellActed` posts `dock-background-acted` only where
  `background-dock.ts` `hearsActed` says so (the test the dock's four actions are taken
  by, `isDockTop`, and Home entered now as the account the host runs as).
- `rust/psibase_broker`: `Broker::permission_of(call)` hands the host the words of a
  `submit_under`, by the call, while that call is open; the same words are the member
  `permission` of the record a `submit` host call carries (`broker.rs`, `SubmitCall`).
  Nothing in the broker decides by them.
- What a page is: the frame says so when it opens the channel (`Channel.page`): the app's
  page at its own address, or a page of the app that Home carries. Never `dock`,
  `dock/<app>` or the terminal page. A page that Home carries is one whose channel a page
  of Home's origin opened for the app (`Channel.shell` is Home's).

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
  address does not see it there: not found is off (and nothing is sent in the background
  from there in any browser: condition 14).
- **psicl:** the file `<home>/<chain id>/<user>/background.json` (0600), beside
  `outside.json` and written as it is (`rust/psicl/src/background.rs`): a list of rows,
  one for each app that asked,
  `[{ "app": "exchange1", "on": true, "reason": "…", "at": 1800000000000 }]`. No row: never
  asked. Only `"on": true` is on. Of two rows of one app (a file somebody edited) any that
  is not on wins: a doubled row never allows. A file that is not a list of rows, one row
  that is not a row among them, or a file that cannot be read, is no rows and allows
  nothing. Read at every use. Its writers are the person's answer to the question and
  `psicl background on|off <app>`, and a write leaves one row for an app (doubled rows
  go, each app with what the rule made of them).

## For Home (its sheet, its settings and its notices are built on Home's own branch)

Home's top page talks to the `/host.html` frame it holds, in the envelope of its `call`,
as for the outside hosts (`ui/src/host/background-dock.ts`; the frame answers ONLY the
dock's top page, and tells only it).

**The question.** When an app's page in Home has its plugin call `background_ask` and the
app was never asked, the host sends on THAT PAGE's channel:

```ts
{ kind: "dock-background-ask",  session, ask, app, reason }   // draw the question; `ask` is its number
{ kind: "dock-background-over", session, ask }                // it is over (the call ended): take it down
```

`reason` is plain text of at most 160 characters: show it as text, AS THE APP'S OWN, under
Home's own sentences (the calls, above: "<App> would like to submit transactions in the
background for the following purposes:" ... ). The supervisor sends no sentence of its
own for the sheet: the words of the question are Home's. Home answers with the first
action below, on the same channel.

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

**Told: an app sent a transaction in the background.** Once for each one, when the
network's answer is known, the frame posts to Home's top window, at Home's origin:

```ts
{
  type: "CLIENT_PLUGIN_MESSAGE",       // the envelope every message of a channel comes in
  channel: "<the channel's name>",     // see "which channel"
  payload: {
    kind: "dock-background-acted",
    session: number,   // the host's, as in `dock-background-ask`
    app: string,       // the app whose plugin sent it: the broker's stamp, an account name
    at: number,        // when the answer was known: ms since 1970, this device's clock
    fuel: string,      // what the network's answer says it was billed: a whole number of the
                       // fuel token's smallest unit, in digits. "": the answer does not say.
                       // TODAY ALWAYS "" (see "Not built")
    applied: boolean,  // true: applied. false: sent, and refused by the network or never answered
    words: string,     // the app's words to `submit_under`, exactly: plain text, one line,
                       // 1 to 120 characters. THE APP'S OWN: show as text, as what the app says
  },
}
```

- **Which channel:** the channel of the app's page it was signed through (a page Home
  carries: Home opened that channel). If that page closed before the answer, another
  channel Home's top page has to the same host: a page of the same app, else any channel
  Home opened for a page or a plugin, else Home's own. So Home takes the kind ON WHICHEVER
  OF ITS CHANNELS IT ARRIVES and reads the app from `app`, never from the channel.
- **Who may hear it** is checked by the frame at that moment, as for the four actions: the
  window is this frame's parent AND that parent is the top window AND its origin is
  `home.<network>` in this frame's scheme and port; and Home is entered, now, as the
  account the transaction was sent as (read by the frame from its origin's records). An
  app's page (in a frame of Home or at its own address), a page of Home's origin that is
  not the top window, and a Home switched to another account since, are posted nothing.
- **Never told:** a transaction a page asked for; one refused before it was signed.
- Nothing is kept for a Home that is not open: if Home's page closed between the sending
  and the answer, the message has nobody to go to (the host's log says so). See "Not
  built".

**Until Home's side is there**, Home drops `dock-background-ask` and
`dock-background-acted` (it does not know the kinds): a never-asked `background_ask` from
a page in Home waits out its page's call and fails with "the call this was asked in ended
before the person answered", and nothing is kept; and a transaction that is sent is told
to a Home that shows nothing. The switch can be set as below.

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

`rust/psicl` keeps the same rule and has the three calls: `src/background.rs` (the limits,
the one test of plain words, the switch, and psicl's own words: the setting's name, the
question, what a person is told) and `src/driver.rs` (`in_background`, `submit`,
`approved`, `push`; the calls in `plugin_call`; `background_over`; the telling: `acted`,
`run_ended`), with `src/tui.rs` and `src/screen.rs` for where a screen shows it. Where the
browser has a PAGE and its CALL, a terminal has a VIEW and its REQUEST, and its sentences
say so: a refusal of a transaction no view asked for begins `host: no view asked for this
transaction: ` and goes on with the sentence of the table above.

- **The rule** is read from the record the broker hands out for the transaction (the
  `submit` host call's one packed `SubmitCall`), each member as named: `root == 0`,
  `confirm`, `joined`, `under`, `from`, `app`, `origin`, `fuel`, `permission`; evidence
  as the record's `submit` holds it. Every account in them is a number and is compared as
  one. The conditions are looked at in the order 1, 2, 3, 4, 13, 5, 7, 8, 11, 10, before
  anything is packed.
- **Condition 7 is a view of the app open at a terminal of this run.** In a broker
  process: a terminal that is attached and has the app's view running, by the process's
  own record. In a psicl with a broker of its own (a script: `psicl <app> <command>`,
  `psicl call`, `psicl session`; or a screen that is no terminal of a broker process): its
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
- Conditions 6, 9 and 12 hold by themselves: psicl has no role in use, makes every
  action's sender the account signed in and signs with that account's one key, and
  publishes nothing with a transaction.
- **Condition 14 needs no condition of its own here.** The terminal that has the app's
  view open (condition 7) is where the person is told, and the transaction is signed for
  that terminal. With no such terminal it is refused by condition 7, before anything is
  signed.
- **`background_ask`** is taken only inside a request the app's own view made that is
  still open. A row answers it, on or off, with no question. Never asked: psicl's own
  question at the terminal whose view asked. THE QUESTION IS PSICL'S OWN, in the same
  fixed sentences as Home's; the app's reason is set apart as what the app says, every row
  of it behind `│`, all of it, and it words nothing of what is approved:

  ```
  psicl asks, for the app exchange1
  Background transactions

  exchange1 would like to submit transactions in the background
  for the following purposes:

    exchange1 says:
    │ Cancel your orders when they expire

  These may use your fuel.
  You will be notified each time it acts.
  You can change this at any time with `psicl background`.

  Allow / Not now
  ```

  "Allow" and "Not now" are kept; closed with neither, nothing is kept and the answer is
  no. A second ask while it is up waits for the same answer. The question is over, and the
  call fails with "background_ask: the request this was asked in ended before the person
  answered", when that request ends, when the terminal leaves, or when the plugin no
  longer waits for the call. A request's time is not counted while a question of psicl is
  open, so it is not the two minutes that end it here.
- **A run nobody sits at** (a script, or a terminal opened with `--yes`) is not asked:
  "background_ask: nobody is here to be asked: open <app> at a terminal to be asked", and
  nothing is kept. A row that is there answers it as anywhere.
- **`wake_at`** is a timer of the run for what is left on its clock, and the clock is read
  again when it comes. One per app; kept while a view of the app is open ("wake_at: a wake
  is kept while a view of <app> is open: none is"; "wake_at: the last view of <app>
  closed").
- **Every background transaction is told**, once, when its answer is known (`Msg::Done`
  for one that `push` signed and handed to the node). What is told has two parts that are
  never mixed: psicl's own sentence, and the app's words (exactly what its plugin gave
  `submit_under`) behind `<app> says: `.

  ```
  exchange1 sent a background transaction. It was applied. exchange1 says: cancel order 7 at its time
  ```

  - psicl's sentence ends with one of: "It was applied." / "It was not applied." (a
    service refused it, the account had no fuel, its key was replaced, or the node did
    not try it) / "No answer: it may still be applied." (`unknown-outcome`: the node
    ended the wait, or the connection ended) / "This run ended before the answer: it may
    still be applied." It does not say why one was not applied: those are a service's
    words, and the plugin has them.
  - **Who is told:** the terminal it was signed for. If that terminal has left since,
    every terminal that is attached. If none is, nobody is there: the developer's log
    has the line.
  - **A command's run** (`psicl <app> <command>`, `call`, `session`: a terminal with no
    screen) has it as one line on its error stream, `psicl: <the line>`, at once. A
    transaction that has no answer when the run ends is told then, as that; nothing is
    waited for.
  - **A screen** has it on both bars, in the colour only psicl draws in, from end to end:
    the title bar has psicl's sentence and `F1: seen`, the status bar has `⚠ <app> says:
    <its words>`. The oldest is shown, and how many more wait. It stays until THE PERSON
    lets it go with the client's own key (F1 or Ctrl-G) or a press on the title bar; the
    key then does nothing else. Nothing an app does lets it go or covers it: not a key
    that goes to a view, not an app's `notice` (which is not shown meanwhile), not an app
    that comes to the front. While a question, the sign-in screen or a view presented for
    another app's request has the bars, it waits behind them, both parts or neither.
  - **Never told:** one refused before it was signed (here or where the key is reached),
    and a transaction a view asked for.
- **The switches are seen and changed with a command** (psicl's screen has no settings
  view). The setting is called "Background transactions" there too:

  ```
  psicl background              the apps that asked, and what each said it is for
  psicl background on <app>     only for an app that asked
  psicl background off <app>
  ```

  ```
  Background transactions:
    exchange1: on
        exchange1 says: Cancel your orders when they expire
  ```

## Not built

- Home's sheet for the question, Home's settings with the switches, and Home's notice of
  each transaction: built on Home's own branch against this section, not here. Until they
  land, what this host posts is dropped by Home.
- **The fuel a background transaction used.** The node's answer to a push (`PushReply`:
  level, outcome, id, block, trace, error) states no billed amount, and the host reads
  nothing else for it. `fuel` is "" in every notice; nothing is estimated. It needs the
  node to state it in the reply (or an event of the fuel service that names the
  transaction).
- **A client log of signed transactions** (Home's Activity). There is none on this branch.
  When there is, a background transaction's entry says it was sent in the background and
  under which words, and a notice that found no Home open is read from it.
- **That Home showed it.** The frame posts the notice; Home does not acknowledge it.
- An app's page under Home that holds its own supervisor frame (not a page Home carries
  on its own channel): it is a page at its own address to this rule, and refused by
  condition 14.
- A settings view in psicl's screen (the command is there).
- In the terminal: no fuel in what is told (as above). A screen that closes before the
  answer comes, or with a line its person has not let go, prints nothing afterwards; the
  other attached terminals are told of an answer that comes later, and with none attached
  only the developer's log has it. There is no list of what was told earlier (no client
  log). Words longer than the status bar are cut with an ellipsis (120 characters need a
  screen about 140 wide).
- **Step two:** Home starting the plugins of the switched-on apps at sign-in, so that an
  app sends with no page of it open. It comes after a fuel budget for each app (#2531);
  until then condition 7 holds, and a wake ends with the app's last page.
- A fuel budget for an app (#2531). Until it is there a background transaction buys no
  fuel (condition 13), and there is no limit of count on what an app sends.
- The question for a page at its own address.
- In a psicl with a broker of its own, the end of a question with the view's request: that
  process keeps no record of its views' requests beside the broker's, so there the
  question ends with the plugin's call or the terminal.

## Tests

`ui/src/host/`: `background-store.test.ts` (the rows; sign-out, erase, another account),
`consent-background.test.ts` (the check's branch, with condition 14),
`host-background.test.ts` (the host: the send rule, `background`, `background_ask`,
`wake_at`; and the telling: once and not before the answer, never for a page's own, not
when refused before signing, `applied: false` when it was sent and not applied, the words
unchanged, which channel), `background-dock.test.ts` (the four actions; who may hear),
`remote-background.test.ts` and `frame-background.test.ts` (the shared worker's wire and
the frame: the `sent` mark across the port, condition 14 at the frame, and that only
Home's top page, entered as that account, is posted the notice), `host-submit.test.ts`
(the key store's side: condition 14, and which failures say the transaction had left),
and `live-wasm.test.ts` (the three calls, a background transaction and its notice through
the real `supervisor.wasm` and a real plugin).
`rust/psibase_client_plugin/tests/background.rs` (the plugin's side of the calls),
`rust/psibase_broker` (`permission_of`).

The terminal host, in `rust/psicl` (`cargo test -p psicl`): `src/background.rs` `tests`
(the limits and the refusal's words, plain words, the rows, the file; the question's
lines; what is told), `src/driver.rs` `tests` from
`a_transaction_no_view_asked_for_is_sent_in_the_background_…` to
`a_wake_comes_by_the_runs_own_clock_…` (the send rule condition by condition, `background`,
`background_ask`, `wake_at`: the cases of `host-background.test.ts` that a terminal has,
on a driver with a real broker, fake modules, and a key store and a home of the test's
own; and the telling: once, at the terminal it was signed for, not before the answer;
not applied and no answer; never for a view's own and not when refused before signing;
the error stream of a terminal with no screen; the terminal that left; the end of a
run), `src/screen.rs` and `src/tui.rs` `tests` (both bars in psicl's colour; behind a
question, the sign-in screen and a presented view; let go only by the person), and
`src/main.rs` `psicl_background_shows_the_apps_that_asked_and_switches_only_those` (the
command).

The terminal host ON A CHAIN, in a real terminal: `rust/psicl/tests/pty_test.py`, phase
P11 (a live driver: `tools/landing/psicl-drivers.sh` runs it with the others, `pty_test.py
--only p11` alone; in no default test pattern). The real `psicl open` in a pseudo-terminal,
a real plugin module and view (`rust/psicl/tests/echo-plugin` with
`rust/psicl/tests/background-view`, given with `--dev` as the app `nft`: the plugin sends
`nft.mint` from a wake, with no request of a view at its root, and asks), a real key in a
real vault, a real push to a node. By what the screen shows and what the chain answers:

- A. the app opens and asks: what it sent before any answer is refused; psicl's question
  is on the screen in the fixed sentences, the app's reason under `nft says:` with every
  row behind `│`; nothing reached the chain, and `psicl background` has no row yet.
- B. "Not now": the plugin is answered no, its next send is refused, nothing reached the
  chain, and `psicl background` lists the app as off.
- C. `psicl background on nft` (after a no the app's asking again is answered no with no
  question, so the command is the way), the app opened again: one transaction, with no
  key pressed and no question, APPLIED ON THE CHAIN (the NFT it minted is the person's,
  and the next id is nobody's), by the broker process that refused before; the person is
  told on both bars, psicl's sentence and `nft says: <the plugin's words>`, until F1.
- D. `psicl background off nft`, the app opened again: refused, nothing more on the chain,
  the person told of nothing.
- E. a second person of the same home: no row, refused, asked afresh, "Allow", one
  transaction applied as that person and told; each person's answers in a file of their
  own (mode 0600), and the first person's stand.

It prints the keys pressed in each step (none for a transaction), and checks that nothing
after the sign-in asked for a passphrase or a key. Whether something was applied is asked
of the chain (Nft's query service), two blocks later where nothing should be. Each of
these was seen to fail from a fault planted in `src/background.rs` or `src/driver.rs`: the
switch on when never asked, "Not now" kept as on, `background off` not written, the
switch read once by a running process, what is told not shown, the answers kept by app
and not by person, the app's reason inside psicl's own sentence, a background transaction
put to the person as a question, and "applied" said of one that was never pushed.

NOT tested: a browser (real windows, IndexedDB, BroadcastChannel; the store runs on an
in-memory IndexedDB in the tests), Safari, Home's side, and for the browser's host a node.
Of the terminal host ON A NODE, only what P11 runs is: one applied transaction of an app
that a screen's person is told of. Not on a node: an outcome other than applied (not
applied, no answer), a wake for a later time (P11's is for now), a key that is locked, a
terminal that left before the answer, two terminals, a run nobody sits at, the bars'
colour (the driver reads text), a plugin fetched from the node (P11's modules are given
with `--dev`), and the lines of `main.rs` and `reflect.rs` that need a plugin from a
node: that `psicl <app> <command>`, `call` and `session` stand in for the app's view, and
that they call `run_ended` when the run is over.

## Open

- Whether Home should acknowledge a notice, so that a host can keep one that was not shown
  (with the client log, above).
- Whether the node's reply to a push should state the fuel billed (for `fuel`).
- Whether the question should hold the page's call open for as long as the sheet is up
  (built: it ends with the call, after a request's two minutes).
- The switch across several devices (the supervisor's shared bucket, when device sync is
  there), and on Safari across sites.
