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
`lib.rs`. See [implementation status](status.md#runtime-and-broker) for the extra
inert imports in some builds.

## The contract has a version, and grows by adding

Views and plugins are deployed by app authors; clients are upgraded by users; neither waits
for the other. So:

- **A version.** A module says the contract it was built for with one more export,
  `contract() -> u32` (`psibase_client_plugin::CONTRACT`, today 1; a module without the
  export is of version 1). A module that answers a request more than once (a live query), or
  asks another module such a request, is of contract 2 (`CONTRACT_STREAMS`): everything of 1,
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

## When an app's client plugin changes on the network

A host runs the client plugin it fetched from the app's site, and the app's author can store
another file there at any time. No host compares on a clock. The node tells that a site
changed, the host notes it, and the file is asked for when somebody next arrives at the app
(issue 2705 for the browser host, issue 2717 for the terminal).

- **Two events say that a site changed, and both go to everybody.** `ipfs`, its UI event of
  index 1, "this account's site changed": the account and the 32 bytes of its new site folder,
  a record of fixed size; it does not say which file. `sites`, its UI event of bit 1,
  `SiteFileChanged { site, path, contentHash }`: one file of a site was stored, replaced or
  removed. Of that one only the plugin's own path counts, `/client/client-plugin.wasm`, or an
  empty path (the event of a file whose path did not fit). Data that is no such record,
  another event of either service and another file's path say nothing. An event says that
  the SITE changed, not that the plugin did.
- **A host's own listeners travel on its one event socket, one filter a service.** The node
  keeps ONE filter for a service on a socket (`packages/local/XEvents`: a `subscribe` and a
  `query` each replace the socket's filter for the service, an `unsubscribe` removes it
  whoever asked). So a host keeps a registry of its own listeners, each a service, a mask of
  its events and the kinds; the reader of the node's block event is the first of them and
  one like any other. What is sent for a service is one filter: the bits and the kinds of
  ALL its listeners, OR-ed, never one listener's alone. That filter matches more than any
  one of them asked for, so an event is handed to a listener only when its service, its
  kind bit and its event bit are the listener's, under whatever number it arrives. A
  plugin's subscription to such a service is a `query` with no mask, which the node reads as
  every event of the service: it IS the service's one filter while it lasts, the listeners'
  events are read from under its number, and when it is over (ended by the plugin, a fork
  switch, a gap) the listeners' filter is put back in its place instead of the service
  being unsubscribed. Only an account's session listens for sites: a node that asks who is
  asking tells a guest of blocks only, and closes the socket of one that asks for more.
- **An event only marks.** Every host that listens is told of every such change on the
  network, and anybody can cause one by writing to their own site. For an app whose plugin
  the host does not run, nothing is done and nothing is kept. For one it runs, the block is
  noted. Nothing is fetched on an event, and nothing is started again.
- **The file is asked for when somebody arrives, and at no other time.** In the browser: when
  a page of the app connects. In the terminal: when a view of the app is opened or entered
  (named on the command line, picked from the list, come back to with the home key, opened
  at a view's request, the landing page when the way leads home). If the node may have
  another file by then, the host asks for the plugin's file once, with the tag of the file
  that runs and the block the answer is to be of (`If-None-Match` and
  `Psibase-At-Least-Block`; the second is a request to wait, as for a query, never a
  condition). The same arrival asks for every running plugin that has no
  page, or no view, of its own: one that another app's plugin addressed, the fuel app's.
  What somebody is looking at is left alone: an open page, and a view that stays in front,
  keep the plugin they have.
- **What a host could not hear, it does not assume.** A file is known as of the block of the
  answer it came in. It may be another when the node told of a change in a later block, when
  the host hears from a later block than that, and whenever the host does not hear of sites
  at all: with no event connection (a host has one once a plugin of it subscribed; a guest
  never listens), after a connection dropped, after a gap in what the node sent for either
  service (for the rest of that connection), and after a fork switch (what was known was of
  the branch that is gone). In each of those every running plugin counts as marked.
- **What the answer does.** _The same file_ (the node's 304, or the same bytes under another
  tag): nothing is started, nothing a plugin holds is touched, and the file is known as of a
  later block. A 304 names no block: it counts as of the block the node had told of when it
  was asked, and an answer asked for before a fork switch settles nothing. _Another file:_
  a plugin is started from it in the place of the one that runs, a new instance that gets
  its `login` and rebuilds from the node. _The node could not be asked, or the new file does
  not start:_ nothing changes, what runs keeps running, and the next arrival asks.
  - _In the browser_ the connect waits for the answer, and the page that connected is
    answered by the new plugin. Every other open page of the app was built for the plugin
    before: it is told so in a state `stale` with the words "`<app>` was updated on the
    network: reload this page", and its calls are refused in those words from then on.
    Earlier, when the event came, the app's open pages were sent the host's own message
    `app-updated { block }`, once until the file has been asked for again: the site changed
    and nothing was restarted for it (the page library of today does not read the message).
    An app whose file is gone where a plugin ran is as an app that never had one.
  - _In the terminal_ the entry does not wait: the request runs beside it and its answer
    comes as a message. On another file every terminal's view of the app is started again,
    from the view file the app has then, and the frame says "`<app>` was updated on the
    network: it was started again". A `clpsi session` or `clpsi call` run enters no view,
    so it keeps the plugin it started. A file that is gone (the node's 404) is no answer
    there: what runs keeps running. A plugin of a `--dev` directory is a file on disk,
    which nothing tells of: it is read again at every entry, and the node is asked nothing
    for it. The terminal compares the bytes that came with those that run (the browser goes
    by the tag alone, and starts a whole file that came under another tag). Where they are
    the same bytes under another tag, that tag is the one held from then on: the next ask
    is answered with a 304 again, and not with the whole file at every ask.
