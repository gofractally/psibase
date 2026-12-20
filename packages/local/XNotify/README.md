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
   asks the app how it reads (below), and wakes the device by the time the
   mark asks for, within the limits.
4. The wake-up is a request **with no content** to the device's push address
   (RFC 8030), signed with the node's key (VAPID, RFC 8292). The key is the
   node vault's `x-notify.vapid`: no key is in a row or in this code.
5. The device asks `POST /pending` with its secret and shows what it is
   given.

A push service learns that a device of this node was woken, and when. It
learns nothing of what for.

## For an app: how its events read

x-notify asks **the server the app registered with the chain's HTTP
service** (`registerServer`), by calling an action of it:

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

- **Who asks is the caller.** x-notify calls the action itself, so the
  sender is `x-notify`. Anybody can put the same action in a transaction and
  name any account: a server that would say anything about an account that
  the event does not say answers `x-notify` and nobody else.
- **An app whose server's code dies when asked, or has not answered in
  `askMs` (a quarter of a second) of the node's time, is left alone for an
  hour**; its notices name the app meanwhile. Another server, or new code,
  is no way to be asked sooner: the hour is the app's. For an event it has
  no words for, a server answers `None`. (A server without the action is
  one of these: it costs one failed call of the node's timer in an hour,
  and nothing else.)
- **An app's answers have `askHourMs` (ten seconds) of the node's time in
  an hour, and all apps' together `askAllHourMs` (a minute).** Past either,
  nobody is asked until the hour is over, and notices name their app. The
  time an asking may take is counted before it is asked. So whatever apps
  do, and however many there are, their servers have at most `askAllHourMs`
  + `askMs` of the node's timer thread in an hour that is counted (under
  twice that in any sixty minutes), and hold it for at most four times
  `askMs` at once.
- It is asked from a call of the node's timer, never in a device's request
  or in the node's hand-over. A device waits for the answer `askS` seconds
  (3) and is then woken with what there is.
- An event with more than 4096 bytes of data is told, and not asked about.
  Neither is an event that will only count (past `oneByOne`): nobody is told
  its words.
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
  service"). Nothing it does there is in a block. THE NODE PUTS NO TIME LIMIT ON A TIMER'S CALLBACK: x-notify sets
  one itself before each app's server runs (`setMaxCpuTime`, which a
  privileged service may call), and a server still running then ends that
  call of the timer and nothing else.
- A path that would leave the app (`https://x`, `//x`, `/\x`, a control
  character, over 256 bytes) is dropped.

## For the dock: the doors

At `x-notify.<network>`. JSON in and out; `Cache-Control: no-store`; another
site's page cannot read an answer (CORS admits origins of the network only).
A refusal is `{"state", "message"}`; `state` is a word to act on.

| Door | Who | |
|---|---|---|
| `GET /key` | anyone | `{"key"}`: the 65 bytes a browser subscribes with, base64url. 503 `locked` (the vault is) or `off` |
| `POST /devices` | the person | `{"endpoint","secret","name","app"}` -> `{"device"}`. Registers this browser, or takes it over for this account, and turns `app` on. 409 `full` |
| `GET /devices` | the person | `{"devices":[{"device","name","added","seen","here","apps":[{"app","on"}]}]}`; `here` with `X-Device` |
| `POST /devices/<id>/apps` | the person | `{"app","on"}`. Off: what waited of it for the device does not |
| `POST /devices/<id>/name` | the person | `{"name"}` |
| `DELETE /devices/<id>` | the person, or the device itself | for a sign-out, when the session is gone already |
| `POST /pending` | the device | `{}` -> `{"notices":[...],"last"}`: all that waits, oldest first, and it waits no longer |
| `POST /have` | the device | `{"ids":[...]}` (64 at most): shown from the socket already; nothing is sent for them |
| `POST /opened` | the device | `{"id"}`: the person pressed it |

- **The person** is the session's token in `Authorization: Bearer`. A cookie
  names nobody here.
- **The device** is `Authorization: Device <id>.<secret>`, or
  `X-Device: <id>.<secret>` beside a session. The id is 16 hex digits; the
  secret is 32 bytes the browser made, base64url. The node keeps its hash.
  An unknown device: 410 `gone` (register again). A wrong secret: 401.
- **A notice** is `{"id","app","title","text","path","at","count"}`.
  `last` is the last one given: what to show when woken and nothing waits.
- **A notice's id** is the base64url of the first 16 bytes of the SHA-256 of
  the packed `NoticeKey {block: u32, service: u64, type: u64, data}`, so the
  dock computes it from an event its socket carried and says `/have`.
  Block 102, service `0x123456789abcdef0`, type `0x4500000000000008`, data
  `named`: `gHXk9z3X3wgRR3fmiGg8rg`.
- **After three** notices of an app shown one by one, the app has one notice
  that counts, `count.<app>`, until the person opens the app
  (`/opened` with that id, or with a notice's).

## For the operator

On the node's own socket only, to what x-admin's check admits, and to no
page: `GET`/`POST /config` (`on`, `contact`, `services`, `limits`),
`GET /apps?app=` and `POST /apps` (`{"app","blocked"}`), `GET /figures`,
`GET /usage?account=`. (`/test` exists on a test node only.)

`services` are the push services the node sends to; by default Google's,
Mozilla's, Apple's and Microsoft's. An address is https and at one of them,
checked when a device registers and each time before it is sent to. A push
service is one whatever host of it an address names: its limit and its
answers are kept under its name in the list.

A push service's answer: 2xx delivered; 404 or 410, the device is removed;
429 or 5xx, the service is left alone as long as it says (a minute if it
does not); anything else, or nothing, `tries` times in a row, the device is
removed.

| Limit | | Default |
|---|---|---|
| `oneByOne` | notices of an app shown one by one before it counts | 3 |
| `countEveryS` | least time between two changes of that count | 60 |
| `appHour`, `appDay` | wake-ups for one account and app; past either, nothing until the person opens it | 20, 100 |
| `quietAfter` | none of the app's last so many opened: one wake-up a day, but for "now" | 10 |
| `deviceBurst`, `deviceEveryS` | a device is woken so many times at once, then once every so long | 10, 180 |
| `serviceMinute`, `appShare` | requests to one push service in a minute; an app has one part in so many | 600, 4 |
| `nowHour`, `nowDay`, `nowDemotedS` | "now" for one account and app; past either it waits as the rest | 5, 20, 300 |
| `unseenDays` | a device not seen so long is sent only "now" | 14 |
| `devices`, `apps`, `pending` | devices of an account, apps of a device, notices kept for a device | 8, 64, 64 |
| `staleS` | a block older than this is told to nobody | 3600 |
| `holdS` | how long a push service is asked to hold a wake-up; a notice older is dropped | 86400 |
| `tries` | failed wake-ups in a row before a device is given up | 5 |
| `askS` | how long a notice waits for its app's words | 3 |
| `askMs` | the node's time one app's server has to answer in one call of the timer; past it the call is ended and the app left alone for an hour | 250 |
| `askHourMs` | the node's time one app has for its answers in an hour; 0: no app's server is asked | 10000 |
| `askAllHourMs` | the same of all apps together | 60000 |

## Known limits

- A timer's callback cannot set a timer (the node's timer service is not
  entered again while it runs one), so every look at a device is arranged
  ahead by the hand-over, a door or a push service's answer. A wait found
  out only in a look, with no look arranged after it, ends with the next of
  those.
- A call of the timer asks at most four apps' servers, and four calls
  follow a block: with more apps than that waiting to be asked at once, the
  rest are told without their words when `askS` is over.
- A simulated node (the tester) has no time limit: that an app's server
  which never answers is ended is shown on a real node
  (`live-xnotify.sh`, the wake-up for its event arrives `askMs` later than
  another's).
- The timers are the node's and do not outlive it: after a restart, what
  waits is looked at with the next marked block or request.
- Usage is logged per account and app (`/usage`); nothing is billed.
