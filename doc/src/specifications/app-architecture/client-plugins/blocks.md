# Block consistency

[Client plugins](../client-plugins.md) / [Plugin model](model.md)

## Everything read is tagged with its block; nothing polls

- **Every answer says the block it was read at.** A subscription's answer and its events by
  their number (one ordered channel); an answer over HTTP by the node's reply headers
  `Psibase-Block` and `Psibase-Block-Id` (`host.read` gives them with the bytes); an applied
  transaction by the block it was applied in (`Applied.block`).
- **A write's block is not a read's.** A read's block is `Psibase-Block` with its id: the
  head the answer was read at. A write's block is the block the transaction is IN: `block`
  (number and id) in the body of the push's reply, which the node answers at the level
  `block`: when that block is published and a query reads it (gofractally/psibase#2419;
  `packages/system/Transact/PUSH-LEVELS.md`). It is the node's own word, on every host: a
  reply whose outcome is not `ok` names no block and gives no receipt, and a block is never
  guessed from the reply's `Psibase-Block`. The receipt's block is the floor of the
  session's next reads.
- **"In block N" is a published block** (gofractally/psibase#2419): the node answers the
  push when block N is its head, so a row the client wrote is tagged with N (and the
  block's id where the host hands it on: clpsi does, the browser host gives the number
  only) as a row that was read is, and follows the one rule below: a read at N or above replaces it, one
  below N is dropped, N under another id (where both are known) is a reset, and `EventsReset` makes it stale at
  once (block N can still be undone until it is final). No row is held on a time limit.
- **State is tagged, and only moves forward.** What a plugin keeps of the chain carries the
  block it is as of (`psibase_client_plugin::stamp`): what is of a higher block replaces it;
  what is of a lower block is dropped (an answer that was on its way while something newer
  arrived); the same number under another id is a reset; an answer that says no block is
  older than anything tagged.
- **A query says the block it wants, and the host says it by itself**
  (gofractally/psibase#2425). Every query a host makes carries the request header
  `Psibase-At-Least-Block: N`: "answer at N or later if you can". A node that knows the
  header waits for N for a bounded time and then answers with what it has (a parked answer
  says `Psibase-Waited`); a node that does not know it answers at once. The header is a
  request to wait, never a condition. N is the FLOOR, and it is the host's: no plugin, view
  or page supplies it.
  - _The floor belongs to a page view_ (browser: `host/floor.ts`, `host.ts` "the floor of a
    page view"), not to the host, which in a shared worker outlives a page. A new page view
    has none and takes the node's head from its first answer. It rises with the block of
    every event the host delivers while the page is open (and of what the legacy relay in
    the page's own frame sends that page), the block the user's own transaction is in (for
    the pages open, and for ten seconds for a page opened right after), and the stamp of
    every answer used. A plugin's read is for the pages of its app and for the page whose
    call it is serving.
  - _An answer below the floor is judged in one place_ (`floor.ts` `judge`; the same rule
    and numbers in `psibase_client_plugin::stamp::against_floor`). At or above, or with no
    stamp: used. 1 to 3 blocks short: the plugin's call stays open, so what is shown is
    kept, and the node is asked again: 3 more times 350 ms apart after an answer the node
    did not wait for, once more at once after one it parked; then the answer is given as it
    is and the floor comes down to it. More than 3 short (the chain the page knew is gone,
    or another node answered): every floor is dropped, the answer is taken, and the
    plugins' subscriptions end with the kind `reset`, at most once in ten seconds. The
    floor is also dropped on `EventsReset` and when the chain's id is another (asked when a
    lost socket speaks again).
  - _Why:_ the node sends a transaction's events when it is applied, which on a producer is
    before its block is the head a query is answered from. A read made because of an event
    of block N was answered at N−1 and nothing asked again: a page did not show another
    account's transaction until it was reloaded. With the floor the read asks for N: one
    request against a node that waits, one more a moment later against one that does not.
  - _What does not carry it:_ an app's `/client/client-plugin.wasm` (a file, not a query), the
    head's stamp (asked to learn where the node is), a subscription (its answer is the
    socket's), and the legacy plugins' requests, which are synchronous: a parked one would
    stop the supervisor's frame for the node's whole wait.
- **A fork is learned of from the socket.** A lower number on another branch cannot be told
  from an older answer by an HTTP reply alone. The event socket says it (`EventsReset`: the
  host ends the subscription with the kind `reset`): every row tagged from that subscription
  is then stale until read again, and the plugin's state says so (`stale`) while it
  re-subscribes; the new answer replaces what was held whatever its block.
- **A plugin never reads again to learn of its own write.** When its transaction is applied
  it changes what it holds from what it wrote, tagged with that block. Where a service emits
  an event for the change, the event does it. Where a service emits none (Profiles'
  `setProfile`, `vserver`'s fuel being used) that is a gap in the SERVICE: a service whose
  state a client shows emits a UI event when it changes.
- **Reading one's own write from another process** (`clpsi call` after `clpsi call`): the
  first says the block its transaction was applied in, the second passes it
  (`--at-least-block N`). Every read made for a block names it to the node
  (`Psibase-At-Least-Block: N`, issue 2425, as the browser's host does): a node that honours
  the header waits for block N itself, for a bounded time, and answers with it. (A query
  this client compiles goes to `/pql`, which no node waits with yet: issue 2791.) Where the
  answer is of an earlier block all the same, the CLIENT asks once more: when the node's
  event socket has said block N as its head, and on no clock (issue 2776). That wait is
  bounded in blocks, never in time: an answer more than 3 blocks short of N when it comes
  (by the socket's head; by the answer's own block where the socket has said none) waits for
  nothing, and one that waits is given as it is when the socket has said 3 blocks and none
  was N (3: the blocks beyond which the node itself does not wait for one). An app that only
  reads has the socket opened for this. It costs the node one socket for a terminal that
  ever met an early answer, and its block event on that socket each block from then on; the
  socket closes when the terminal ends, as a subscription's does, and not sooner. An answer
  that is early again is given as it is and the terminal says that it is ("not live" on its
  title bar, a line on a command's error stream); so is the first answer while the socket is
  down.
  The node keeps nothing of it but the request it waits with.
- **A transaction is trial-run against the node's last head**, always, in parallel with
  others; that head can be older than the block whose events this client already has. What a
  trial says is speculative: nothing is shown to the user from it but "not applied", with the
  reason. The client's rule: a push says the block the client's own state is of
  (`push_transaction?after=N`, gofractally/psibase#2368) and the NODE holds the transaction,
  untried, until its head is there (N is the host's: no page and no plugin supplies it or any
  part of it); so a refusal is a refusal, reported once in the
  service's words, and nothing is sent a second time. A node that does not hold it (its head
  did not get there in the node's time, N is too far ahead, it holds enough already, or the
  push came without an account's session) says "Not tried: …": that is reported in the
  node's words as something that did not happen, and is not sent again either. A push
  without an account's session names no block.
- **Nothing polls.** That a plugin's state changed is said by its runtime (`card_changed` to
  the host, when a table was written, at most about once a block; a write marked as
  bookkeeping does not count); the broker passes it to the landing page's plugin, which asks
  that app's card again then and at no other time.
