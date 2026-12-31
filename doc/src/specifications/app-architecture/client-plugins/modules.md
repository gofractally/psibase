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
  `contract() -> u32` (`psibase_client_plugin::CONTRACT`, today 3; a module without the
  export is of version 1). From 3 on an action a module adds to a transaction is numbers and
  bytes (`host::Action`: its method by its number and, where it names one, its service by
  its account's number); a module of 1 or 2 hands its method as text, which no client reads,
  and no client runs one. A module that answers a request more than once (a live query), or
  asks another module such a request, is of contract 4 (`CONTRACT_STREAMS`): everything of 3,
  one more answer to a request being served, and the host's word that the asker let go. A
  client carries more than one answer only from such a module and only to one. A host checks it once, right after instantiating the module and
  before anything is delivered to it.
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
