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
   anybody's request. A notice goes at most a second after its time (and
   what the node's timer is late by): a look that is not for now is for the
   next whole second, one look for a second.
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
  app adds it, is never called. **The schema is read by the call of the
  timer that asks the app, and nowhere else**: not in the node's hand-over
  of a block, not in a request. It is read the first time an event of the
  app is told here, and then at most once an hour for the app (so a server
  that gains the action is asked within the hour); until that first call,
  which the hand-over arranges for at once, the notice waits as for an app
  that is asked, and after it nothing waits for an app whose server has no
  such action. The read runs under the app's own time (`askMs`): a schema
  that takes too long to read, or a read that dies, ends that one call and
  is the app's dead call (below), and what it took is counted as the
  app's. **An app that names another server** than the one that was looked
  up **is not asked until the hour is over**, and nothing is read for it:
  its notices name the app meanwhile. Naming another server buys no read.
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
  ends its own call and keeps no other app's words back. Of the apps whose
  notices wait for words, the one asked longest ago is asked next. A
  notice whose `askS` is over is asked about no more.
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
| `POST /opened` | the device | Home | `{"id"}`: the person pressed it |

- **The person** is the session's token in `Authorization: Bearer`. A cookie
  names nobody here.
- **The device** is `Authorization: Device <id>.<secret>`: that, and
  nothing else, opens a device's doors (`/pending`, `/have`, `/opened`, and
  its own `DELETE`). No person is asked for there, so a session is no part
  of it, and the host page has no door to them. `X-Device: <id>.<secret>`
  beside a session is for `GET /devices` only, to say which of the
  person's devices is this one (`here`). The id is 16 hex digits; the
  secret is 32 bytes the browser made, base64url. The node keeps its hash.
  An unknown device: 410 `gone` (register again). A wrong secret: 401.
- **Which requests arrange a look** (a timer of the node's): one that
  passed a door's check, so proved the operator, a person or a device, and
  is not a `GET`. The key, a page's question, every refusal and every
  reading arrange nothing. A request arranges for the soonest eight times
  at which a device is to be looked at.
- **One push address, one account**, however the address is written (the
  host's case, a default port): registering it for another account takes
  the browser over. A query is part of the address as it is. **An address
  that names another port than 443 is refused** (400 `bad`).
- **Removing a device settles the wake-up that is on its way for it**,
  whoever removes it: what it was charged is given back, and an answer
  that comes for it later is nobody's. Removing a device and registering
  its address again is no way to be woken sooner (below, "An account's
  new addresses").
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
  under the old key, and the node does not remove a device that took a
  wake-up before for it. The dock compares `GET /key` with the key it
  subscribed under and, if they differ, removes its device and registers
  again. **A browser must subscribe under the key `GET /key` gives**: an
  address that never took a wake-up and is refused as not this node's is
  given up after `tries` refusals (below).

## For the operator

On the node's own socket only, to what x-admin's check admits, and to no
page: `GET`/`POST /config` (`on`, `contact`, `services`, `limits`),
`GET /apps?app=` and `POST /apps` (`{"app","blocked"}`), `GET /figures`,
`GET /usage?account=`. (`/test` exists on a test node only.)

`GET /apps?app=` says who answers for an app (`reader`), whether that
server words notices as it was looked up (`words`: its schema declares
`noticeFor`; `null` where that was not looked up, within the hour, for the
server the app names now: a reading looks nothing up), whether it is asked
now (`asked`), and what the app's answers and all apps' took of the node's
time this hour (`usedMs`, `allUsedMs`).

`GET /figures` has two days of counts: `blocks`, `events`, `stale`,
`blocked`; `kept`, `had`, `full`, `same` (an event that was the same as
one of its block); `wakes` (wake-ups decided and given to the node to
send), `delivered`, `refused`, `failed` (a push service answered and did
not take it for what it is; a 401 or 403 that is the registrant's is
among them), `gone`, `denied` (a push service did not take a wake-up from
this node, 401 or 403, and that is not counted against the device),
`notLeft` (no push service answered: it never left the node, or nothing
came back, or its device was removed while it was on its way), `locked`
(the vault was locked, or did not sign, when a wake-up was due); `given`,
`counted`, `opened`; `asked` (calls of the timer spent on an app: its
server's schema looked up, its server asked, or both), `askDied` (those
that never came back) and `schemaReads` (those that read a schema). And
for each push service: `minute`, `refusedUntil`, `refusals` (refusals for
a time in a row) and `takenUnder` (the key, by its number in the vault,
under which the service last took a wake-up).

`services` are the push services the node sends to; by default Google's,
Mozilla's, Apple's and Microsoft's. An address is https, at the port
https has (443, named or not) and at one of them, checked when a device
registers and each time before it is sent to. A push service is one
whatever host of it an address names: its limit and its answers are kept
under its name in the list. (On a test node a stand-in the operator named
may be plain http and at any port.)

A push service's answer: 2xx delivered; 404 or 410, the device is removed;
429 or 5xx, the service is left alone (next paragraph); 401 or 403, see
"Whose failure"; anything else it answers (a redirect, another 4xx),
`tries` times in a row, the device is removed.

**A push service that refuses for a time (429, 5xx) is left alone for as
long as it says, and a minute at the least**: `Retry-After: 0` is not "at
once". A minute longer after each refusal in a row (two minutes after the
second, fifteen at most; longer where it says longer), counted for the
service as one. When the time is over the service is tried with ONE
wake-up: until its answer is in (a minute at most) no other goes to that
service, and the devices that wait look again every two seconds. So a
service that keeps refusing gets 11 requests in the first hour (in the
minutes 0, 1, 3, 6, 10, 15, 21, 28, 36, 45 and 55) and 4 an hour from then
on, however many devices wait. The first answer that is no such refusal
ends the count. Nothing of it is counted against a device or an app.

**Whose failure "not from this node" (401, 403) is.** The node keeps, for
each device, under which of its keys a push service last took a wake-up
for it, and for each push service under which key it last took one for
anybody.

- A device that took a wake-up before: the node's (the operator replaced
  the key, or the service stopped accepting the node). Not counted; the
  device is left alone ten minutes and is not given up for it.
- An address that never took a wake-up, at a service that takes what the
  same key signs for others: the registrant's (a browser subscribed under
  another key and registered here is refused like that at will). It counts
  toward giving the device up like any other refusal of the address:
  `tries` of them and it is removed. Asking `/pending` does not begin that
  count again for an address that never took a wake-up.
- An address that never took a wake-up, at a service that has taken
  nothing this key signed: nobody can tell (the node's own key or contact
  may be what is refused). Not counted, left alone ten minutes, and bound
  by the account's back-off below.

**An account's new addresses.** Its addresses that never took a wake-up
share one back-off, kept for the account and not for the device: a device
that is removed and registered again is a new device, and any account can
register an address nothing answers at as often as it likes. A wake-up for
such an address that was not taken (nobody answered; any answer but a 2xx
or a refusal for a time; or the device was removed with the wake-up on
its way) is counted for the account, and none of the account's such
addresses is sent to for a minute after it, a minute longer after each,
fifteen at most. They go one at a time: while one is on its way the
others wait (a minute at most), and when a push service takes it they
are looked at at once, so a person's second new browser is not kept
waiting by this. The count begins again an hour after the last such failure,
and by nothing else (not by another device of the account being woken).
**So an account has at most 11 tries at addresses that never took a
wake-up in an hour (minutes 0, 1, 3, 6, 10, 15, 21, 28, 36, 45, 55), and 4
an hour kept up, whatever it registers and removes.** A device a push
service has taken a wake-up for is not held by this. Of the account's
such addresses, which come due together, the one tried least goes first
("Who is sent to first in a look"): a new browser has its first wake-up
when the back-off is over, and is not kept behind one that keeps failing.

**Only what a push service answered counts toward giving a device up.** A
wake-up nobody answered (it never left the node: no way out, a name that
does not resolve, a socket that does not open, the call that was to send
it ended; or nothing came back) is the node's failure, however often and
for however long: it is counted in `notLeft` and against nobody, what it
was for waits, and the device is tried again a minute later, a minute
longer after each in a row, fifteen minutes at most, until a push service
answers. A vault that is locked, or does not sign, is the node's failure
too: the device is tried again in a minute.

**What a wake-up is charged, and when it is given back.** A wake-up that
is decided uses the device's turn, one of each app's wake-ups for the
account in the hour and the day (of the apps whose notices were its
reason), and one of the push service's minute. All three are given back
where it never left the node (`notLeft`, the vault). The device's turn and
the apps' counts are given back, and the service's minute stays counted
(the request reached it), where the service refused for a time (429, 5xx)
or did not take it from this node (401, 403, where that is not the
registrant's): the wake-up goes again and is counted then. A wake-up that
was delivered, or refused for what it is, stays charged. A wake-up on its
way to a device that is removed is given back in full, as one that never
left.

**Who is sent to first in a look.** The devices a push service has taken
a wake-up for (2xx), up to 32 in a call of the timer; then one device that
none has ever taken one for, the one that is due longest, and no more of
those in that call (each has a look of its own). The node's HTTP service
may end the call that asks it to send where no socket opens, and nobody
knows that of a new device's address: any account can register one that
passes for a push service's and opens no socket, and do it again. So the
only send an account can make end a call at will is the last of its call,
and keeps nobody else waiting. (Registration is not rate-limited; how
often such an address is tried is: "An account's new addresses".)

A device that was only ever refused (for a time, or as not this node's),
or never answered, has had no wake-up taken: it is among the second kind,
with the devices that are new, and is not sent to before them for having
been answered. Of the devices of that kind that are due at the same time,
the one that was tried least goes first, and of those the lower number.
An account's addresses that never took a wake-up wait for the same time
(the account's back-off) and go one at a time, so this is what lets a
person's new browser have its first wake-up when the back-off is over (a
quarter of an hour at most), and not after a dead or refused one of the
same account for as long as events come.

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
| `tries` | wake-ups in a row that a push service answered and refused for what they are, before a device is given up | 5 |
| `askS` | how long a notice waits for its app's words | 3 |
| `askMs` | the node's time an app's server has to answer in one call of the timer; past it the call is ended and the app left alone for an hour | 250 |
| `askHourMs` | the node's time one app has for its answers in an hour; 0: no app's server is asked | 10000 |
| `askAllHourMs` | the same of all apps together | 60000 |

## Known limits

- A timer's callback cannot set a timer (the node's timer service is not
  entered again while it runs one), so every look at a device is arranged
  ahead by the hand-over, a door asked by somebody (not a reading), or a
  push service's answer. A wait found out only in a look, with no look
  arranged after it, ends with the next of those. At most 256 looks are
  arranged at a time; a look for a time is for a whole second, and the
  looks for the devices that are due now (one for each 32, and one for
  each that no push service has taken a wake-up for, eight at a time) are a
  millisecond apart; none while notifications are off, and none for a
  request that proved nobody. The count of them is kept with each row in
  one transaction, and is righted from the rows wherever it would refuse
  a look and whenever no look is left. With 256 arranged,
  the last gives way to one that is sooner, and one that is later than all
  is not arranged: the devices of such a look have no look at their time,
  and are found by the look that the next hand-over, request of somebody or
  push service's answer arranges, or by any later look. (With nothing
  giving way, a notice for now would wait for the first of 256 looks.)
- A request or a push service's answer arranges for the soonest eight
  times, the hand-over of a block for the soonest 64: what is to be looked
  at after those has its look arranged by the calls that come after.
- A wake-up is sent in a call of the timer. If the node's HTTP service
  ends the call where it cannot open a socket, the device is found a
  minute later as one whose wake-up did not leave (`notLeft`), and devices
  that were to be sent to after it in that call are sent to by the next
  look. For a device a push service has taken a wake-up for, that is the
  node's or the service's trouble and not an account's doing; a device
  none has taken one for is the last of its call.
- A device no push service has taken a wake-up for yet shares one place in
  a look with all others like it: its first wake-up goes when its turn
  comes among them, the one due longest first (of those due at the same
  time, the one tried least), a look for each. **How long an
  honest new device waits behind dead ones:** an account has one such
  address tried at a time and 11 tries an hour, so N dead ones ahead of it
  take N accounts; it is sent to by look N+1. Eight looks, a millisecond
  apart, are arranged by each hand-over, each request of somebody that is
  not a reading, and each answer or failure that comes back, so with the
  dead sends failing as they do that is about N looks one after the
  other (N milliseconds and the looks' own time); where nothing comes
  back and nothing else arranges, the looks after the first eight wait
  for the next hand-over or request. That is until a push service takes
  a wake-up for it: from then on it is among those that go first. (One
  that is answered and refused, 429 or 403, stays one a look until then.)
- A device at an address no push service ever answers at is never given
  up for that: it is tried when the account's back-off lets it (4 times an
  hour kept up, for all such addresses of the account together) while
  notices wait for it, and its notices go when they are a day old
  (`holdS`). The person removes it, or the account's limit of devices
  (`devices`) is what bounds them.
- A wake-up that never left gives the push service's minute back only in
  the minute it was decided in. Found later (a minute on, where the call
  that was to send it ended), the minute it took one of is over: it held
  one of the service's `serviceMinute`, and one of its app's part, for
  the rest of that minute and no longer.
- A wake-up on its way to a device that is removed is given back in full,
  as one that never left, though its request may have reached the push
  service (nobody can tell at the removal). So a removal can keep one
  request out of the service's minute and the app's count. A device that
  is registered again is a new one, and its wake-ups are bound by the
  account's back-off: 11 such removals an hour for an account at most,
  beyond one for each device that took a wake-up before.
- `marked` asks the chain's HTTP service who answers for an app
  (`getServer`) once for each distinct app of the block that has an event
  told to somebody here. That is a call in the hand-over, bounded by the
  apps of one block; no schema is read there.
- Two calls at once that arrange a look are one after the other by the
  node's lock on its local state, which arranging a look now takes for
  the whole of it. No test makes two calls at once: the tester runs one.
- Of the apps that wait for words a call sees those of the 64 oldest
  notices that can still be asked about: an app with 64 or more such
  notices older than another app's is asked before it, and the other's
  notices go without words if `askS` ends first. (The line is by time, not
  by app.)
- A hand-over arranges one call of the timer for each app of the block that
  is asked, one more for each 64 notices, sixteen at most, and one that
  closes. With more apps than that waiting to be asked at once, or with a
  call lost to an app whose code died, the rest are told without their
  words when `askS` is over.
- An app's server with a large schema costs the reading of it once an hour,
  in the call of the timer that asks that app and of that app's time: more
  than `askMs` of it, and the app is left alone for the hour as one whose
  code died.
- The first event of an app that is told here waits for the timer's call
  that looks its server up (arranged at once by the hand-over; `askS` at
  the longest), whether or not the server words notices.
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
  since `isTestNode` answers only the node's HTTP service). They are not
  behind a build feature: the package's build has no place for one
  (`cargo psibase test` builds the package under test exactly as
  `cargo psibase package` does, and the gate's commands for it are not
  this package's), and a second build of the service for the tests would
  mean no chain test runs what ships. What it costs a node that is not a
  test node: each reading of the clock, and each send, reads this
  service's own test row, which is not there (one read of a missing
  row); x-admin's row is read only where that row exists, at `/test`, and
  for an address that is not https or names another port.
- The timers are the node's and do not outlive it: after a restart, what
  waits is looked at with the next marked block or request.
- Usage is logged per account and app (`/usage`); nothing is billed.
