# x-notify

Wakes a person's devices for the events an app marked
(gofractally/psibase#2854). A node-local service: nothing here is chain
state, and a node has it only if its operator installs it
(`psibase install --local XNotify`).

## What can be counted on

**A marked event is handed over at most once and possibly never; a push is
best effort; the app's own state is the truth.** Nothing here promises that
a notice arrives. What a notice would have said is in the app, and the count
on the app's icon shows it when the person next opens Home.

## How it goes

1. An app marks a UI event (`UI_EVENT_NOTIFY_BIT` and a how-soon step, in
   the event's type) and names its readers.
2. When the block is final the node hands its marked events to
   `x-notify::marked`. Nobody else can call it. The node hands nothing over
   until a device is registered and the operator has notifications on.
3. For each reader's device that has the app on, x-notify keeps a notice,
   asks the app how it reads if the app says how (below), and wakes the
   device by the time the mark asks for, within the limits.
4. The wake-up is a request **with no content** to the device's push address
   (RFC 8030), signed with the node's key (VAPID, RFC 8292). The key is the
   node vault's `x-notify.vapid`: no key is in a row or in this code. It is
   sent from a call of the node's timer, never in the hand-over or in
   anybody's request.
5. The device asks `POST /pending` with its secret and shows what it is
   given.

A push service learns that a device of this node was woken, and when. It
learns nothing of what for.

## For an app: how its events read

An app that says nothing has notices that name it and say "New activity".
An app that wants its own words gives **the server it registered with the
chain's HTTP service** (`registerServer`) this action:

```rust
#[action]
fn noticeFor(account: AccountNumber, kind: u64, data: Vec<u8>) -> Option<NoticeText>

pub struct NoticeText {
    pub title: String, // 80 characters are shown
    pub text: String,  // 80 characters are shown
    pub path: String,  // where a press goes, in the app: "" or from a single "/"
}
```

`account` is whose notice it is, `kind` the event's type as a socket carries
it, `data` the event's data. `None`, or an empty title: the notice names the
app and says "New activity". An example: `test/app`.

- **A server is asked only if the schema it published declares
  `noticeFor`.** x-notify reads the schema the server's account has with the
  chain's package service (`packages.getSchema`; a package's install
  publishes it, `psibase deploy` with a schema does). It does not find out
  by calling: a server without the action, which is every server until its
  app adds it, is never called, nothing waits for it, and none of the
  node's time is counted for it. The schema is read when the app's
  registered server changes and once an hour, so a server that gains the
  action is asked within the hour.
- **Who asks is the caller.** x-notify calls the action itself, so the
  sender is `x-notify`. Anybody can put the same action in a transaction and
  name any account: a server that would say anything about an account that
  the event does not say answers `x-notify` and nobody else.
- **The title is wholly the app's.** Whose notice it is, the dock says
  itself, from the notice's `app`: it does not take the app's name from
  the title. A line with a control character in it (a line break, a tab,
  an escape) is no words at all: the notice names the app. Characters that
  are written as nothing or turn the text around them are not refused
  here: the dock holds every line it shows to the shared plain-text rule.
- **An app whose server's code dies when asked, or has not answered in
  `askMs` (a quarter of a second) of the node's time, is left alone for an
  hour**; its notices name the app meanwhile. Another server, or new code,
  is no way to be asked sooner: the hour is the app's. For an event it has
  no words for, a server answers `None`.
- **One call of the node's timer asks one app**, so an app whose code dies
  ends its own call and keeps no other app's words back.
- **An app's answers have `askHourMs` (ten seconds) of the node's time in
  an hour, and all apps' together `askAllHourMs` (a minute).** Past either,
  nobody is asked until the hour is over, and notices name their app. What
  is charged is the time that was used: an answer, what it took; a call
  that died, the time that passed until the next call found it (at most
  `askMs`). It is counted as the whole `askMs` beforehand and righted
  after, so servers have at most `askAllHourMs` + `askMs` of the node's
  timer thread in an hour that is counted (under twice that in any sixty
  minutes), and one holds it for at most `askMs` at a time.
- It is asked from a call of the node's timer, never in a device's request
  or in the node's hand-over. A device waits for the answer `askS` seconds
  (3) and is then woken with what there is.
- An event with more than 4096 bytes of data is told, and not asked about.
  Neither is an event that will only count (past `oneByOne`): nobody is told
  its words. Two events of one block that are the same in type and data
  are one notice.
- **What a server learns by being asked.** It is asked about an account
  only when that account has its app on in some browser, and once however
  many browsers that is. SO AN APP CAN TELL WHICH ACCOUNTS HAVE ITS NOTICES
  ON: count that as known to the app (as a site knows who subscribed to
  its pushes). It learns nothing of which browsers or how many, of a push
  address or a device's secret, or of any other app.
- **What the call lets a server do.** It runs as a timer's callback does:
  what it can do when it answers a request for one of its pages, it can
  do here, and no more. It can read the chain's state and call other
  services (as itself). It cannot write the chain's state ("database cannot
  be written in subjective context"), write a node-local database (x-db:
  "Service cannot write this db", unless the chain made it privileged),
  open a socket or have the node send a request (local services only), or
  call back into x-notify or the node's timer service ("Cannot reenter
  service"). Nothing it does there is in a block. THE NODE PUTS NO TIME
  LIMIT ON A TIMER'S CALLBACK: x-notify sets one itself before the app's
  server runs (`setMaxCpuTime`, which a privileged service may call), and a
  server still running then ends that call of the timer and nothing else.
- A path that would leave the app (`https://x`, `//x`, `/\x`, a control
  character, over 256 bytes) is dropped.

## For the dock: the doors

At `x-notify.<network>`. JSON in and out; `Cache-Control: no-store`. A
refusal is `{"state", "message"}`; `state` is a word to act on.

**Each door is for one page and answers no other.** An app's page is code
nobody vouched for, and it is a subdomain of the network like any other:
with a person's valid token, or a device's valid secret, it is refused
(403 `page`, nothing in it that a page may read, no CORS leave), and so is
its `OPTIONS`. The page is the request's `Origin`:

- **the host page**, `https://supervisor.<network>`, where a person's
  session is: the person's doors;
- **Home**, `https://home.<network>`, its page and its worker
  (`home.<network>/sw.js`), which hold the device's secret: the key and the
  device's doors;
- **no `Origin`**: answered, with the same token or secret (a terminal, a
  script). No page of another origin can make such a request: each door
  wants a header of the page's own, and a browser names the page on a
  request that carries one. Two rules keep that true, and each has a test:
  **a device's secret opens a door only from a request header**, never
  from the address or the body; and **no door that gives and forgets, or
  changes anything, answers `GET`** (405).

| Door | Who | From | |
|---|---|---|---|
| `GET /key` | anyone | Home | `{"key"}`: the 65 bytes a browser subscribes with, base64url. 503 `locked` (the vault is) or `off` |
| `POST /devices` | the person | the host page | `{"endpoint","secret","name","app"}` -> `{"device"}`. Registers this browser, or takes it over for this account, and turns `app` on. 409 `full` |
| `GET /devices` | the person | the host page | `{"devices":[{"device","name","added","seen","here","apps":[{"app","on"}]}]}`; `here` with `X-Device` |
| `POST /devices/<id>/apps` | the person | the host page | `{"app","on"}`. Off: what waited of it for the device does not |
| `POST /devices/<id>/name` | the person | the host page | `{"name"}` |
| `DELETE /devices/<id>` | the person | the host page | |
| `DELETE /devices/<id>` | the device itself | Home | for a sign-out, when the session is gone already |
| `POST /pending` | the device | Home | `{}` -> `{"notices":[...],"last"}`: all that waits, oldest first, and it waits no longer |
| `POST /have` | the device | Home | `{"ids":[...]}` (64 at most): shown from the socket already; nothing is sent for them |
| `POST /have` | the device, beside a session | the host page | the same, with `X-Device` |
| `POST /opened` | the device | Home | `{"id"}`: the person pressed it |

- **The person** is the session's token in `Authorization: Bearer`. A cookie
  names nobody here.
- **The device** is `Authorization: Device <id>.<secret>`, or
  `X-Device: <id>.<secret>` beside a session. The id is 16 hex digits; the
  secret is 32 bytes the browser made, base64url. The node keeps its hash.
  An unknown device: 410 `gone` (register again). A wrong secret: 401.
- **One push address, one account**, however the address is written (the
  host's case, a default port): registering it for another account takes
  the browser over. A query is part of the address as it is.
- **A notice** is `{"id","app","title","text","path","at","count"}`.
  `last` is the last one given: what to show when woken and nothing waits.
  The dock words the app's name itself, from `app`, and holds `title` and
  `text` to the shared plain-text rule before it shows them.
- **A notice's id** is the base64url of the first 16 bytes of the SHA-256 of
  the packed `NoticeKey {block: u32, service: u64, type: u64, data}`, so the
  dock computes it from an event its socket carried and says `/have`.
  Block 102, service `0x123456789abcdef0`, type `0x4500000000000008`, data
  `named`: `gHXk9z3X3wgRR3fmiGg8rg`.
- **After three** notices of an app shown one by one, the app has one notice
  that counts, `count.<app>`, until the person opens the app
  (`/opened` with that id while the app has such a notice, or with the id
  of a notice the device was given). Any other id opens nothing.
- **The key can change** (the operator replaced the vault's). A push
  service then takes nothing this node signs for a browser that subscribed
  under the old key, and the node does not remove the device for it. The
  dock compares `GET /key` with the key it subscribed under and, if they
  differ, removes its device and registers again.

## For the operator

On the node's own socket only, to what x-admin's check admits, and to no
page: `GET`/`POST /config` (`on`, `contact`, `services`, `limits`),
`GET /apps?app=` and `POST /apps` (`{"app","blocked"}`), `GET /figures`,
`GET /usage?account=`. (`/test` exists on a test node only.)

`GET /apps?app=` says who answers for an app (`reader`), whether that
server words notices (`words`: its schema declares `noticeFor`), whether
it is asked now (`asked`), and what the app's answers and all apps' took of
the node's time this hour (`usedMs`, `allUsedMs`).

`GET /figures` has two days of counts: `blocks`, `events`, `stale`,
`blocked`; `kept`, `had`, `full`, `same` (an event that was the same as
one of its block); `wakes`, `delivered`, `refused`, `failed`, `gone`,
`denied` (a push service did not take a wake-up from this node: 401, 403),
`locked` (the vault was locked, or did not sign, when a wake-up was due);
`given`, `counted`, `opened`; `asked` (calls of the timer that asked an
app's server) and `askDied` (those no answer came back to).

`services` are the push services the node sends to; by default Google's,
Mozilla's, Apple's and Microsoft's. An address is https and at one of them,
checked when a device registers and each time before it is sent to. A push
service is one whatever host of it an address names: its limit and its
answers are kept under its name in the list.

A push service's answer: 2xx delivered; 404 or 410, the device is removed;
429 or 5xx, the service is left alone as long as it says (a minute if it
does not); 401 or 403, the service does not take what this node signs (a
replaced key, or the node is not accepted): the device is left alone for
ten minutes and is not given up for it; anything else, `tries` times in a
row, the device is removed. Nothing coming back, or a wake-up that could
not leave, counts the same toward `tries`, and the device is tried again
a minute later for each failure in a row. A vault that is locked, or does
not sign, is the node's failure: the device is tried again in a minute and
nothing is counted against it.

| Limit | | Default |
|---|---|---|
| `oneByOne` | notices of an app shown one by one before it counts | 3 |
| `countEveryS` | least time between two changes of that count | 60 |
| `appHour`, `appDay` | wake-ups for one account and app; past either, nothing until the person opens it | 20, 100 |
| `quietAfter` | none of the app's last so many opened: one wake-up a day, but for "now" | 10 |
| `deviceBurst`, `deviceEveryS` | a device is woken so many times at once, then once every so long | 10, 180 |
| `serviceMinute`, `appShare` | requests to one push service in a minute; an app has one part in so many | 600, 4 |
| `nowHour`, `nowDay`, `nowDemotedS` | "now" for one account and app; past either it waits as the rest | 5, 20, 300 |
| `unseenDays` | a device not seen so long is sent only "now"; 0: the rule is off | 14 |
| `devices`, `apps`, `pending` | devices of an account, apps of a device, notices kept for a device | 8, 64, 64 |
| `staleS` | a block older than this is told to nobody | 3600 |
| `holdS` | how long a push service is asked to hold a wake-up; a notice older is dropped | 86400 |
| `tries` | failed wake-ups in a row before a device is given up | 5 |
| `askS` | how long a notice waits for its app's words | 3 |
| `askMs` | the node's time an app's server has to answer in one call of the timer; past it the call is ended and the app left alone for an hour | 250 |
| `askHourMs` | the node's time one app has for its answers in an hour; 0: no app's server is asked | 10000 |
| `askAllHourMs` | the same of all apps together | 60000 |

## Known limits

- A timer's callback cannot set a timer (the node's timer service is not
  entered again while it runs one), so every look at a device is arranged
  ahead by the hand-over, a door asked by somebody, or a push service's
  answer. A wait found out only in a look, with no look arranged after it,
  ends with the next of those. At most 256 looks are arranged at a time,
  each for a whole second; none while notifications are off, and none for
  a request that proved nobody.
- A wake-up is sent in a call of the timer. If the node's HTTP service
  cannot open a socket for it, that call ends there: the device is found a
  minute later and counted as failed, and devices that were due after it in
  that call are looked at by the next look (devices that failed before are
  looked at last, so that is rare).
- A hand-over arranges one call of the timer for each app of the block that
  is asked, one more for each 64 notices, sixteen at most, and one that
  closes. With more apps than that waiting to be asked at once, or with a
  call lost to an app whose code died, the rest are told without their
  words when `askS` is over.
- An app's server with a large schema costs the hand-over the reading of
  it, once an hour for each such app whose events somebody here is told.
- A simulated node (the tester) has no time limit: that an app's server
  which never answers is ended is shown on a real node
  (`live-xnotify.sh`, the wake-up for its event arrives `askMs` later than
  another's). That the node's limit bounds a timer's callback is shown
  there and nowhere else: on the Rust node by that timing, on the C++
  node not at all.
- What an app wrote is refused for control characters only. Characters
  that are written as nothing or turn the text around them (the bidi
  overrides) are left for the dock's shared plain-text rule.
- The rows that count usage (an app for an account; an app's asking) are
  not erased: they are what billing will read. There are at most as many
  as accounts times apps that had a notice kept here.
- The test node's tables and `/test` door are in the service that ships:
  the chain tests run the shipped service. They answer on a test node
  only, by x-admin's rule (which this service reads from x-admin's row,
  since `isTestNode` answers only the node's HTTP service).
- The timers are the node's and do not outlive it: after a restart, what
  waits is looked at with the next marked block or request.
- Usage is logged per account and app (`/usage`); nothing is billed.
