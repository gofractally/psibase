# Module boundary and versioning

[Client plugins](../client-plugins.md) / [Plugin model](model.md)

## The wasm boundary

Client plugins and terminal views are core WebAssembly modules. Each exports its
linear memory as `memory` and uses these functions to exchange messages:

```
imports (module "psi"):  send(ptr, len)       one packed envelope out; returns at once
                         log(ptr, len)
                         now_ms() -> u64
exports:                 alloc(len) -> ptr
                         deliver(ptr, len)    one packed envelope in; runs tasks until all wait
                         schema(out) -> len   methods, events, tables
envelope (pssz): { instance, request, in_reply_to?, from, to, method, body, … }
```

The `schema` export exposes the psio schema generated from Rust declarations at build
time. With one way in and one way out, and every message packed by psio, the module
does not need separate WebAssembly Interface Types (WIT) declarations, `cargo component`
or browser transpilation. The [legacy plugin loader](migration.md) uses components.

A host takes what a module hands to `send` only within two mosts, which it asks by
lengths alone before it copies anything out of the module's memory
(`rust/psibase_broker/src/send_bounds.rs`). One packed envelope is at most 34,603,008 bytes
(33 MiB: a table call's most and 1 MiB. The largest thing a module sends is a table call's
arguments, 32 MiB, and the envelope adds its own fields; the figure is made from the table
call's own). The envelopes one delivery leaves are together at most 69,206,016 bytes
(66 MiB: two envelopes of the most, so two table calls at their most go out in one delivery,
each in its envelope). An envelope over either is refused
whole and nothing of it is copied: the delivery fails, the broker ends the instance, each
call the module was to answer ends in words (`instance-ended: the module stopped`), and the
log says which most (`an envelope is at most 34603008 bytes`,
`the envelopes of one delivery are together at most 69206016 bytes`). No module is relied
on to hold them: a module need not be built on the library, so the broker's check is the
check. Both hosts ask the same two figures: the terminal's `send` names the broker crate's
function, and the browser's has its one declaration of them (`host/wasm-module.ts`), held
to the broker's by the cases of `rust/psibase_broker/tests/data/send-mosts.json`.
`supervisor.wasm` asks the first figure once more where its host hands it an envelope.
What has a most and what has none: what a module sends has these two, and a table call
has its own ([browser status](browser-status.md#plugin-tables)); a host's own answer to a
module's `read` and `query` does not come by `send` and has none here.

In one pass a module is handed at most 4096 messages of each of two kinds. A pass is one
call of the broker's `pump`: the messages modules send each other until every module waits
for the client. The broker keeps two counts by address (an app's plugin and its view each
have their own), each from nothing at each pass and each with the one figure: what others
BEGIN for the address (a request, a notification), and what ANSWERS a call of its own (an
envelope with `in_reply_to`: an answer, a failure, an item of a stream, the host's `held`).
One more than the figure of either is not delivered.

Past the first count the module the message was for is not ended. A request is refused to
its sender in words
(`host: <to> takes no more requests in this pass: 4096 messages were for it`), and a
notification is not delivered and the log says so with both addresses
(`<from> to <to>: not delivered: 4096 messages were for <to> in this pass`); only a module
that sent the notification to itself is ended, which is its own doing. The module they were
for goes on, and it is still handed the answers to its own calls. One thing it has open
fails then: a request that waited for a person's decision is handed to the plugin once more
when the plugin says the decision is made; that delivery is of the first count, and past
the figure the request is failed to its requester in the words above.

Past the second count the module is ended, as a failed delivery ends it: the log says
`<address> stopped: more than 4096 messages were for it in one pass`, each call the module
was to answer ends in words
(`instance-ended: the module was stopped: more than 4096 messages were for it in one pass`),
and what it asked is withdrawn. The second count is of every answer the module is handed in
the pass, whatever its call was made for and however many answers one call has. So other
modules can fill it, and have the module ended, in three ways:

- By the requests they send it, where the module makes calls to serve a request. A call that
  counts is one to another module, or a host call the broker answers itself inside the pass:
  one it refuses, `dismiss`, and a transaction's calls but for those that wait for a host
  (the ones that submit it, and `tx_prove` while the host has not said which verify services
  are the app's). What a host answers comes between passes and is in neither count. A module
  that makes at most one such call for each request it serves, each answered once, and has
  no other call answered in that pass, is not ended by the requests it is sent: at most 4096
  requests are handed on, and they draw at most 4096 answers. A module that makes k such
  calls for each request it serves can be ended by a sender of more than 4096 / k requests in
  one pass, where the answers come in that pass: with two calls a request, 2048 requests are
  served, and the first answer for the 2049th ends the module.
- By the items of a stream. Each item is an answer: a module whose one call is answered with
  more than 4096 items in one pass is ended by the module it asked.
- By `held`. It is said once for each time a request comes to wait for a person's decision:
  to the requester of that request, and to the requester of each request above it that is
  not held already (32 requesters at most). A callee that refuses one request with
  `needs-user` again and again has nobody told again. But a callee's `present`, its
  `needs-user` refusal and its `dismiss` are all handled inside the pass, so one call can be
  answered `held` and then its answer in one pass, two of the count: a module that makes one
  call for each request it serves can be ended by a sender of more than 2048 requests in one
  pass, where its callee holds each. And a request above is said `held` anew for each
  request below it that comes to wait after its last hold ended.

The refusal a sender is handed is an answer to its own call and is counted as one, so a
module that asks without end is ended by its own count. A
module that was ended so is not started again in that pass, and none is started at an
address that had its most of what others begin for it (its login could not be handed): a
request for it is refused in the words above, a notification for it is not delivered and
the log says so, and nothing is loaded. The other modules go on, and the pass ends: each
message handed in it is of one of an address's two counts. The figure is declared once, in the
broker (`MAX_IN_A_PASS`, `rust/psibase_broker/src/broker.rs`), which is the pump on both
hosts. What the figure does not bound: the time of one delivery (a module that never returns
from `deliver`); how many envelopes one delivery leaves (their bytes have the two mosts
above, their number has none, so a pass is bounded in deliveries and not in envelopes
carried or in host calls put out); a loop that passes through the host (what the host hands
a module between two passes is not counted, and a view run outside the broker is no member:
it enters by the host each time, and what comes out for it is not counted); the log (one
line for each notification that is not delivered, and the notifications of one delivery
have no most in number); the depth of a chain of calls, the open requests and the broker's
memory; and how many modules there are.

The runtime entry points are in `rust/psibase_client_plugin/src/rt.rs` and
`lib.rs`. The client plugins that pack a service's actions are built for `wasm32-wasip1` with
six inert WASI imports (`fd_write`, `environ_get`, `environ_sizes_get`,
`clock_time_get`, `proc_exit`, `random_get`) because the `psibase` crate needs them.
The build puts each app's client plugin where its package takes its site files from,
`<App>/client-plugin/dist/client/client-plugin.wasm` (`CMakeLists.txt`,
`CLIENT_PLUGIN_APPS`, and `roles-ui.cmake` for MultiAuth, Roles and AuthSig). See
[implementation status](status.md#runtime-and-broker).

## The contract has a version, and grows by adding

Views and plugins are deployed by app authors; clients are upgraded by users; neither waits
for the other. So:

- **A version.** A module says the contract it was built for with one more export,
  `contract() -> u32` (`psibase_client_plugin::CONTRACT`, today 5; a module without the
  export is of version 1). From 3 on an action a module adds to a transaction is numbers and
  bytes (`host::Action`: its method by its number and, where it names one, its service by
  its account's number); a module of 1 or 2 hands its method as text, which no client reads,
  and no client runs one. 5 is one step from 3 (4 was the number of `CONTRACT_STREAMS`,
  which went to 6 in the same step): a table's page is read with `table_scan`, whose
  cursors are the rows' keys as bytes, and `table_range` is gone; and the envelope's last
  member is `lends`. A client of 5 runs modules of 5 and of 6 and refuses an older one whole
  (`CONTRACTS` in `rust/psicl/src/wasm.rs`, `OLDEST_CONTRACT` in `host/wasm-module.ts`).
  A module that answers a request more than once (a live query), or
  asks another module such a request, is of contract 6 (`CONTRACT_STREAMS`): everything of 5,
  one more answer to a request being served, and the host's word that the asker let go. A
  client carries more than one answer only from such a module and only to one. A host checks it once, right after instantiating the module and
  before anything is delivered to it.
- **What the step names and no client acts on yet is refused in words.** A request or a
  notification whose envelope lends accounts (`lends`) is refused where it comes in, until
  lending is built (`a request that lends accounts is refused: this client does not carry
  what is lent`), and a reply lends nothing: every envelope a module is handed is built by
  the broker and lends none. From contract 5 and 6 on the method name `last_say` is the
  host's alone: a module's request or notification by that name is delivered to no module
  (`last_say: only the client asks a sign-in service its last say, and this client does not
  ask it`), so no module can be called it by another module. A module's host call `show`,
  `shown` or `who_signs` is answered `no such method`, as by a host without it, and no host
  is handed it (`rust/psibase_broker/src/broker.rs`).
- **A host refuses what it does not know, in words.** A module of a version the host does not
  run is not started. Where the app would have been shown the host says, in its own words
  and its own region, which side is behind ("built for a newer client: update the client" /
  "built for an older contract: ask the app's author"); the way home is the host's; every
  other app keeps working. Never a garbled screen, never silence.
- **Changes are additive, and then the number stays.** A new member of a record is a
  _trailing optional_ (pssz records carry their writer's header: a reader that does not know
  the member skips it, and a record without it reads as none); a new method or host service
  is one more name (something older answers "no such method", which the asker handles); a
  new failure kind is one more word. A frame's hit regions were added this way: a client
  built before them shows the views of now, and the client of now shows views built before.
  The number changes only for what an older reader cannot ignore.
  **One limit of "a trailing optional"** (found by test, `host/wasm-module.test.ts`): a pssz
  record whose size is BOUNDED (every member of fixed or bounded size) writes its offsets as
  wide as that bound allows, and a reader takes the width from the record it knows. So the
  rule holds for a record that is already of unbounded size (it has text, bytes or a list
  without a bound), and for a bounded record when the added member is itself bounded within
  the old offset width. Appending a member of unbounded size to a bounded record changes the
  width of its header, an older reader cannot read it, and that IS a contract change. On the
  event socket the bounded records today are `EventsSubscribed`, `EventsReset`, `EventsGap`,
  `EventFilterRequest`, `UiEventBody` (its data is at most 2048 bytes) and `BlockEvent`;
  `EventsOfBlock`, `QueryResult`, `EventQueryRequest` and `EventSocketRequest` are unbounded.

Every host follows the same rule: the browser host checks the same export.

Failures carry a kind (`psibase_client_plugin::kind`): `declined`, `chain`,
`unknown-outcome`, `instance-ended`, `not-signed-in`, `host`, `needs-user` and
`refused`. `needs-user: no-terminal: …` is the terminal host's word for "nobody is there
to be asked", which is not `declined`. A subscription's end carries a kind too:
`no-place`, `lost`, `too-slow` or `reset`. The wait before a full node is asked again
is the host's.
