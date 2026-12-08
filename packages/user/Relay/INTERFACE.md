# The relay service's interface

gofractally/psibase#2448. What a calling service, a carrier and a page
need. The specification is the design book's `services/relay.md`; where
this package differs from it, the difference is listed under
[Differences from relay.md](#differences-from-relaymd).

`relay` carries a message from a service on one chain to a service on
another. On the sending chain a service calls `relay.send`. On the
receiving chain `relay` accepts the message on a proof, records the
delivery once, and puts the message in an inbox, from which the service
the message names takes it. `relay` calls no service.

## Types

```rust
// relay_core (packages/user/Relay/core), re-exported by the `relay` crate.
pub type ChainId   = psibase::Checksum256;  // [u8; 32]: the id of the chain's first block
pub type ChannelId = psibase::Checksum256;  // sha256(pssz((chain, consensusState registered with)))
```

```cpp
struct ChainId   { psibase::Checksum256 value; };   // PSIO_REFLECT(ChainId, transparent(), value)
using  ChannelId = psibase::Checksum256;
```

Both are 32 bytes on the wire, with no header.

**A chain's own id** is the id of its first block. The node keeps it in
the status row. A service gets it by calling `relay.chainId()`, or reads
it itself: `StatusRow.chainId` in the native database
(`kv_get::<StatusRow, _>(&KvHandle::new(DbId::Native, &[], KvMode::Read), &status_key())`).

**Another chain's id** is not something a service can look up from a
name: it is given by whoever asks for a transfer, and checked against the
channels `relay` holds (`relay.endorsed(chain)`, `relay.channel(id)`). A
page gets it from the other chain's node: `relay+1`'s query `chainId`.

## Sending

```rust
// Rust: relay::Wrapper::call().send(to_chain, to_service, payload, days)
fn send(toChain: ChainId, toService: AccountNumber, payload: Vec<u8>, days: u16) -> u64
```

```cpp
// service `relay`, method `send`
uint64_t send(ChainId toChain, psibase::AccountNumber toService, std::vector<char> payload, uint16_t days);
```

| | |
|---|---|
| `toChain` | The chain the message is for. It is refused on any other |
| `toService` | The service that takes the message there |
| `payload` | At most 1024 bytes. `relay` does not read it |
| `days` | How long the sending chain keeps the proof, 1 to 30 |
| Returns | `seq`: the message's number among those from this chain to `toChain`, from 0 |
| `fromService` | Is the caller of `send`, set by `relay`. A caller cannot name another |

**Sending needs no channel and no registration.** It needs the chain id
and keeps one counter per chain id. A message is tied to a channel only
where a receiving chain proves it on one. So for a service that both sends
and receives, the choice of channel matters where it receives (inside
its own receiving action) and where it decides what a chain id means to it (which
vault): not in `send`.

## Receiving

`relay` calls no service. A message proven on this chain is put in an
INBOX, and the service it is for takes it, in an action of its own:

```rust
// Rust: relay::Wrapper::call().take(channel, seq)
fn take(channel: ChannelId, seq: u64) -> Option<Received>

pub struct Received {           // relay::Received
    pub fromChain: ChainId,     // the channel's chain
    pub fromService: AccountNumber,
    pub payload: Vec<u8>,       // the bytes as sent
}
```

```cpp
// service `relay`, method `take`
struct Received { ChainId fromChain; psibase::AccountNumber fromService; std::vector<char> payload; };
std::optional<Received> take(ChannelId channel, uint64_t seq);
```

| | |
|---|---|
| Who gets a message | The service it is for, and no other: `relay` looks it up under (channel, THE CALLER, `seq`). Any other caller is answered nothing |
| Once | The message is returned and its inbox row removed. It stays marked delivered: its proof cannot put it back |
| Nothing (`None`) | It has not been delivered on that channel, it was taken already, or it is not for the caller |
| If the caller's action fails after `take` | Its whole transaction fails, and the message is in the inbox as before. The proof need not be posted again. A receiver cannot lose a message, and a receiver that always fails holds back nobody else's |
| A channel is part of who a message is from | An inbox row is keyed by its channel. A message delivered on channel X is never returned by `take(Y, seq)`: there is no row under Y |
| Deliver and take in one transaction | `relay.checkpoint` (if needed), `relay.deliver`, then the receiving service's action, the proofs as claims. If the service's action fails, the delivery is undone with it and is made again |

**What a receiving service's action looks like.** For example
`receive(channel, seq) -> bool`, callable by ANYONE, any number of times:

```rust
#[action]
fn receive(channel: ChannelId, seq: u64) -> bool {
    let Some(message) = relay::Wrapper::call().take(channel, seq) else { return false };
    // 1. `channel` is the one channel this service accepts for message.fromChain;
    // 2. message.fromService is one it accepts;
    // 3. message.payload validates as its own type.
    // Refuse by failing: the message then stays in the inbox.
    true
}
```

**A receiving service accepts messages from a chain on exactly one channel
of it.** A delivery is recorded per channel, so a message proven on two
channels of one chain id is in the inbox once for each.

| The receiver must | Why |
|---|---|
| Decide from `channel` and `fromService`, and from nothing its caller says | Anyone can call its action. What it does must depend only on what `take` returned |
| Validate `payload` as its own type before reading it | It comes from another chain |

**An inbox has a limit.** At most 256 messages wait for one service on one
channel, or the number that service set for itself with
`relay.setInboxLimit(limit)` (its own to call; zero: nothing is delivered
for it). A message for a service whose inbox on that channel is full is
left out of the delivery: not marked, not kept; the same proof delivers it
later, once the service has taken something. Nobody else's message waits
for it, and another channel's inbox for the same service is its own count.

So A SERVICE THAT LEAVES ROWS IT WILL NEVER TAKE BLOCKS ITSELF. A
receiver must be able to take every row, including one it has no use for:
a message from a service it does not accept, or bytes it cannot read. Take
it and drop it (return without failing): that is the service's choice
inside its own action. An action that FAILS on such a message leaves it in
the inbox for good. A service's inbox is its own to empty and its own to
pay for: `relay` has no way to discard for it.

## Calls a service can make

| Action | Returns | |
|---|---|---|
| `chainId()` | `ChainId` | This chain's id |
| `endorsed(chain: ChainId)` | `Option<ChannelId>` | The channel this chain's producers endorsed for that chain id, if any |
| `channel(id: ChannelId)` | `Option<Channel>` | The channel, if there is one |

```rust
pub struct Channel {            // relay::tables::Channel
    pub channel: ChannelId,
    pub chain: ChainId,
    pub start: Checksum256,     // the consensusState the channel was registered with
    pub name: String,
    pub consensus: Checksum256, // the consensusState now held
    pub changes: u32,           // changes of producers followed since `start`
    pub endorsed: bool,
    pub anyOneProducer: bool,   // the sending chain is crash-tolerant (CFT): any ONE of its producers can forge
    pub descentProven: bool,    // the producers were proven to descend from the chain id
    pub verifiers: Vec<Verifier>,   // { service: AccountNumber, codeHash: Checksum256 }
}
```

A service cannot read `relay`'s tables directly (a service reads only its
own account's rows): it uses the actions above.

**Endorsement.** This chain's producers endorse at most one channel per
chain id, once: a second `endorse` for the same chain id is refused, and
there is no withdrawal. So `endorsed(chain)` goes from none to one channel
and never changes after. A channel with `anyOneProducer` is never
endorsed.

## Actions for carriers and people

| Action | Who | |
|---|---|---|
| `register(chainId, name, claim: DescentClaim) -> ChannelId` | Anyone | Adds a channel. `claim`: that the chain `chainId` has the consensus `claim.consensus` in force after `claim.changes` changes of producers since its first block. The transaction carries the claim's digest. `relay` keeps no address of the other chain: where its nodes are is each user's own to know |
| `endorse(channel)` | This chain's producers (`producers+3`) | Marks the channel services use by default for its chain id. Once per chain id |
| `checkpoint(channel, claim: CheckpointClaim)` | Anyone | `claim`: the checkpoint of the channel's chain, its range root, and the consensus it starts from and ends at. The transaction carries the claim's digest. Saves the range root, and takes `toConsensus` and the count of changes as held. One already held is skipped |
| `deliver(channel, claim: EventsClaim, messages) -> Vec<u8>` | Anyone | `claim`: the leaves of one block under the range root held for the checkpoint `claim.checkpoint`. The transaction carries the claim's digest. `messages`: each `{ key, message }`, the event's key and bytes on the sending chain. Marks each message delivered and puts it in the inbox of the service it is for. Calls no service. One already delivered is skipped. Any number at any time: there is no order and no window. Returns, for each message in the order given, what became of it: 0 delivered now, 1 already delivered, 2 left out because the inbox of its service on the channel is full (`relay::outcome`). A carrier is not done with a message that was left out |
| `setInboxLimit(n)` | A service, for itself | The most messages that wait for it on one channel. Zero: nothing is delivered for it |

### What relay keeps of deliveries

| Table | Key | Value | |
|---|---|---|---|
| Delivered | channel, `seq` ÷ 4,096 | 512 bytes: a bit a message | A bit is set when the message is proven here, and never cleared. A row is made when the first of its 4,096 numbers is delivered. One bit a message, for good |
| Inbox | channel, receiving service, `seq` | The sending service and the payload | One row a message delivered and not yet taken |
| Waiting | channel, receiving service | How many rows of the inbox | Read and rewritten by each delivery and each take: with the limit's row, two more rows read and one more written a delivery |
| InboxLimit | service | The limit it set | Only for a service that set one |

| Who pays | |
|---|---|
| The inbox row | Whoever delivers writes it: its key (48 bytes) and the sending service and payload: 16 bytes and the payload, at most 1,040. Whoever takes frees it |
| The delivery bit | Whoever delivers rewrites the 512-byte row; the first delivery of each 4,096 numbers makes it |
| Filling a service's inbox with real messages | Costs, on the sending chain, a transaction that calls `relay.send` for each message, and on this chain the write of each row. It delays and blocks nobody else's message. The rows are that service's own to empty |

## Proofs

A CLAIM IS 32 BYTES, AND WHAT IT CLAIMS IS AN ACTION'S ARGUMENT. A
transaction that stands on a proof carries three things for it:

| Where | What | Who reads it |
|---|---|---|
| The transaction's claims | `Claim { service: verify-rly, rawData: sha256(pssz(variant<CheckpointClaim, EventsClaim, DescentClaim>)) }`: 32 bytes | The node, which gives it to `verify-rly` with its proof before any action runs; and `relay`, through `transact`'s `getTransaction` |
| An argument of the relay action | The claim itself: `checkpoint(channel, claim)`, `deliver(channel, claim, messages)`, `register(chainId, name, claim)` | `relay`: it computes the digest of its argument and requires the transaction to carry exactly that claim: the service `verify-rly` and those 32 bytes. It reads nothing else of the claims |
| Beside the transaction, where a signature goes | The claim proof: `pssz(ClaimProof { claim: the variant, proof: variant<CheckpointProof, EventsProof, DescentProof> })` | `verify-rly`: it requires that the claim in the proof hashes to the transaction's claim, then checks the proof against it. It reads no state |

So everything a transaction asserts is in an action's arguments, where a
person can be shown it, and stays there after the proof is pruned.

| | |
|---|---|
| What is hashed | The pssz of the VARIANT, which begins with the index of its kind (0 checkpoint, 1 events, 2 descent): never the bare claim. A claim of one kind never has another kind's bytes, so no other byte is put before it |
| The same 32 bytes under another verify service | Prove nothing: `relay` looks for its claim under `verify-rly` only |
| What `merkle+1` gives a carrier | As before: the claim's bytes (`pssz` of the variant) and the proof's bytes. The carrier hashes the first, and packs the two together as the claim proof (`relay_core::ClaimProof::pack`) |
| What it adds to a transaction | The claim was once in the claims; now its digest is, and the claim is in the action and in the proof. Measured (`the_cost_of_a_delivery` prints it). A checkpoint claim, 138 bytes: 307 bytes with its proof (169 more), 169 once the proof is pruned (31 more). An events claim of one message, 105 bytes: 237 with its proof (132 more), 132 once pruned (27 more) |
| The types | `relay_core` (`core/src/lib.rs`, `core/src/change.rs`): relay.md's, member for member |
| A header or a consensus inside a proof | Declared as bytes: the same bytes on the wire as the node's type in that place, read as carried and never encoded again |
| A message's key | The pssz bytes of (`toChain`, `seq`): 41 bytes: the byte 40, the chain id, the number little-endian |
| A message's leaf | `sha256(00 ‖ pssz(Leaf{emitter: relay, key, value: the message's bytes}))`, computed by `relay`, never taken from a carrier |
| The range-root leaf | Emitter `merkle`, key the checkpoint's block number (four bytes, little-endian), value the range root |
| A commit | A signature over `sha256(byte 39 ‖ pssz(CommitMessage{block_id, producer, signer}))`, with the producer's `auth` key, checked by calling the verify service that key names |
| A producer with no key (its claim names no service) | Refused wherever a signature is checked: the node accepts any bytes as such a producer's signature |

What `verify-rly` checks is relay.md's two tables, in `relay_core::check_checkpoint`
and `check_events`, and for a registration `check_descent`. It rests on
the sending chain's BFT safety: see the consensus documentation.

**A change of producers** (`relay_core::check_change`). Out of a BFT set
it is accepted on what every node of the sending chain holds and itself
accepts the change on: the confirm the change's last block E carried, of a
block C of the change (from E's `commitNum` to E), with the commits of a
deciding share of the outgoing set and of the incoming set over C's id.
C's header names the change as pending, so those commits vouch for
exactly these new producers taking office from the block that started the
change. Out of a crash-tolerant set it is accepted on E's signature by a
producer of that set.

| The check assumes | |
|---|---|
| A pending change of producers is never replaced | Nothing signed covers E when C is below it, so the proof does not show that E became final or that the change ended as C names it. Today the sending chain can replace a pending change (when a verify service's code changes during one). A confirm of a block before the replacement then proves a change that did not end that way, and a channel that took it can follow the chain no further. No message can be forged by it. Which remedy the chain takes is open on relay.md |
| `ProducerChange` can gain an optional last member | A proof that E is final (a later confirm and the headers to it) can be added to the proof without changing a claim |

### What a channel's proof of descent shows

| It shows | It does not show |
|---|---|
| The header given is the chain's first block: its bytes hash to the chain id | That the chain id is the chain a person means: that is the person's choice at registration (RL-R17) |
| That block names the first producers and their keys | |
| Each change of producers since, in order, to the consensus registered | That keys of producers long retired have not leaked: with them a false line could be signed from the same first block |
| A change out of a BFT set: a deciding share of the outgoing set, and of the incoming set, committed the change's last block | |
| A change out of a crash-tolerant set: ONE producer of that set signed the change's last block | That the block is irreversible: a crash-tolerant set gives no such proof. At that link the descent rests on one producer's word |

Every chain begins crash-tolerant with the producer that booted it, so
every chain's first change (to BFT) is a link of the last kind: it rests
on the word of the producer that booted the chain. A chain whose first
producer has no key signs nothing and cannot be registered.

## The sending chain's side: `merkle+1`

| Query | Gives | State |
|---|---|---|
| `identity { chain first consensus consensusState head irreversible range }` | The chain id, the first block's header, the consensus now in force, the head, the irreversible block, the range length | Built |
| `proofs(relay, keys, changesKnown, checkpointsHeld) { found proven waiting checkpoints checkpointsWaiting }` | For the keys asked: the events, each block's `EventsClaim` and proof with its checkpoint, and each checkpoint's claim and proof | Built |
| `checkpoint(number, changesKnown) { claim proof }` | One checkpoint's claim and proof | Built on the node's records |
| `producerChanges(from)`, and `descent { claim proof }` (the registration's claim and proof, put together) | What registering the chain needs | Built on the node's records |

`checkpoint`, `descent`, `producerChanges` and the `checkpoints` of
`proofs` need a node that keeps the records below: on a node that does
not (the C++ node and the C++ tester today), a query that reads one
fails. A carrier that names a checkpoint as held is not given its proof,
and the events' part of `proofs` is then chain state alone.

### The start of a block

The range tree grows by one leaf a block. The chain calls the `events`
service at the start of every block; `events` calls `blockStart` on the
service that asked it to (`events.callAtBlockStart`, from the `merkle`
account alone), which the merkle package does when it is installed. A
block cannot start if that call fails.

| Rule | |
|---|---|
| Only a service that asked is called | A merkle service without `blockStart` never asks. An `events` service that is ahead of it calls nothing, and the chain's blocks start as before |
| A merkle service that has asked must keep `blockStart` | Replacing it with code that lacks the action, while it is registered, stops the chain. It asks to be called no more (`callAtBlockStart(false)`) before such a change |
| `blockStart` cannot fail on any state | It requires no row to exist or to be well formed, no number can overflow, and a row it cannot read is treated as absent |
| Cost | At a block's start `events` reads one more row of its own. `merkle.blockStart` reads three rows (the status row, the range length, the range now growing) and in a range with no merkle event writes nothing |

### What the node must make readable

`merkle+1` builds a checkpoint's proof and a registration's proof from the
node's own records. It holds the range-root leaf's path (the merkle
account's rows) and reads headers with `db.blockHeader`. What it reads of
the node's records:

| What | Keyed by | Value | Kept |
|---|---|---|---|
| Confirms | The number of the block confirmed; read in order (the first at or after a checkpoint) | The bytes the node holds: `pssz(BlockConfirm{blockNum, commits, nextCommits?, aggregate?, nextAggregate?})` | For a block at or just after every checkpoint block: about 30 days |
| Producer changes | The block that started the change; read in order | The headers that started it, that its proof is of, and that ended it; and the proof: the confirm the last block carried, or out of a crash-tolerant set that block's signature | For good |
| The first block's header | | Its bytes, packed without `authCode` | For good. A node that joined from a snapshot has no block log that old |

The Rust node keeps these (`rust/node/psinode-native/LIGHT-RECORDS.md`:
`blockConfirm` 96, `producerChange` 97, `firstBlock` 98), and the `db`
service lets `merkle+1` read them. A tester chain does not: in tests a
checkpoint's proof is put together by the test (`relay-testing`), which
holds the producer's key.

## The relay app's client plugin

`relay`'s `/client-plugin.wasm` (`client-plugin/`, interface crate
`relay-client-api`): the carrying interface `relay.carrier`, which another
app's plugin asks through the broker.

```rust
fn carried(from_chain: String, to_chain: String, seq: u64) -> Carried;  // { state, ready_at_block, from_service, payload }
fn carry(from_chain: String, seq: u64);
fn waiting(channel: String, first: u64) -> Waiting;   // the calling app's own inbox on the channel
fn provider(chain: String) -> String;            // the root host entered for the chain; empty: none
fn set_provider(chain: String, root: String);    // empty root: removes it
```

It asks the chain it is on through its own service, and THE OTHER CHAIN
through the host's `outside` call (gofractally/psibase#2456,
`packages/user/Supervisor/OUTSIDE-HOSTS.md`), at a provider the user
entered.

| | |
|---|---|
| A provider | The root host of a network that runs the other chain (`example.org`, `example.org:8443`), typed by the user once per chain. A name, not a link and not a number address. Kept by the plugin on the device, for the signed-in user and FOR THE APP WHOSE PAGE ENTERED IT: another app's page neither sees nor changes it. `relay` on the chain keeps no address |
| The hosts asked | TWO: `relay.<root>` and `merkle.<root>`. The user's list of outside hosts matches a host exactly, so each is its own entry, for (the app whose page asks, `relay`, the host): for the bridge's page, (`bridge`, `relay`, `relay.<root>`) and (`bridge`, `relay`, `merkle.<root>`) |
| A host not on the list | The call fails with `not-allowed: <host> is not on your list of outside hosts for <app> through relay…`, which names the host and says there are two. Nothing is contacted |
| How it asks | `GET /graphql?query=…`: no header of the plugin's, no body, so no preflight. The other chain's `relay+1` and `merkle+1` answer any origin with no session |
| What comes back | NOT TRUSTED. It is parsed; an answer that is another chain's, another message than the one asked for, or a claim about another chain is refused in words. What passes is shown as that chain's word (`not-sent`, `waiting`, `ready`, and the sender and payload beside them) or handed to this chain as evidence, which `verify-rly` and `relay` check. No answer chooses a host, an account or an action |

`carried`, by where it is asked:

| Asked on | No provider of the other chain | With one |
|---|---|---|
| The receiving chain | `delivered` (in the inbox; with the sender and payload, which this chain proved), `taken`, or `not-received` | `delivered`, `taken`, `not-sent`, `waiting` (with `ready_at_block`: the checkpoint block of the sending chain that must be final), `ready` |
| The sending chain | `not-sent`, or `sent` | `not-sent`, `sent`, `delivered`, `taken` (the receiving chain's word) |

On the sending chain it does not tell `waiting` from `ready`: that is this
chain's `merkle+1` to say, and a plugin asks only its own service.

`carry(from_chain, seq)`, on the receiving chain:

| | |
|---|---|
| What it submits | ONE transaction of relay's own actions, shown to the user: `checkpoint` (if this chain lacks the checkpoint) and `deliver` with the one message, each with its claim as an argument; the evidence is each claim's 32-byte digest for `verify-rly`, with the claim and its proof beside it. Never an action of the service the message is for: the message then waits in the inbox, and taking it is the caller's to arrange |
| A chain with no channel here | The same transaction begins with `register`, with the proof that the chain's producers descend from its chain id. The user is asked first, in the client's own question: "Receiving this message also adds chain <id> to this chain's list of chains it can hear from. It trusts nobody by that." A no is `declined`, and nothing is sent |
| Already delivered | Answers; nothing is asked of anybody and nothing is sent |
| `no-provider: …` | No provider of that chain is entered |
| `not-ready: …` | Not sent, or its checkpoint block is not final yet (the words say which block) |
| `inbox-full: the receiver's inbox is full: N waiting of limit L …` | Asked before the transaction, so nothing is paid for. If the inbox fills between the look and the transaction, the transaction is applied, `deliver` leaves the message out, and the same failure is answered. The host tells a plugin that a transaction was applied, not what an action returned: the plugin asks this chain whether the message is marked |

NOT YET POSSIBLE IN A BROWSER, from another app's page: the browser host
signs a transaction that carries evidence only when every action is of
the page's own app (`packages/user/Supervisor/ui/src/host/consent.ts`),
and a carry from the bridge's page is relay's actions. That rule is the
host's to settle. In the terminal client a carry asked of relay itself
(`clpsi call relay carry …`) is relay's own.

`waiting(channel, first) -> Waiting { waiting, limit, full, messages: [{ seq, from_service, payload }] }`:
THE CALLING APP'S OWN INBOX on a channel. The service asked of `relay+1`
is the app whose plugin calls, by the broker's word; the call has no
argument that names a service, so a plugin learns of its own app's inbox
here and of no other. At most 50 messages a call, lowest first.

## Queries

`relay+1`, at host `relay.<root>`, path `/graphql`. Public: no session.
Hashes and chain ids are hex; a `seq` is decimal text.

| Query | Gives |
|---|---|
| `chainId` | This chain's id |
| `chains { channel chain start name consensus changes endorsed anyOneProducer descentProven nextSeq }` | The registered channels. `nextSeq`: the lowest number not delivered |
| `knownSet(chain, channel) { channel consensus changes }` | The consensus held for a chain, and the changes followed |
| `hasCheckpoint(chain, number, channel)` | Whether that checkpoint's range root is held |
| `delivered(channel, seq)` | Whether the message has been delivered on the channel: proven here once, in the inbox or taken |
| `message(channel, service, seq) { state fromService payload }` | One message, for the service it is for: `not-delivered`; `waiting` (in the inbox, with who sent it and its bytes); `taken` |
| `messageAt(channel, seq) { state toService fromService payload }` | The same, for an asker that does not know which service the message is for: with `waiting`, the service it is for as well. It looks through the inboxes of the channel that hold something, at most 500; beyond that it is refused and `message` is asked |
| `taken(channel, service, seq)` | Delivered, and no longer in that service's inbox |
| `inbox(channel, service, first) { waiting limit full messages { seq fromService payload } }` | A service's inbox on a channel: how many wait, the limit, and the waiting messages from number `first` on, lowest first, 50 at a time (ask again from the last number plus one). A carrier asks before it pays for a delivery that would be left out; a page says the receiver's inbox is full |
| `notDelivered(channel, first, below)` | The numbers from `first` on and below `below` that are not delivered, lowest first, at most 100: what a carrier carries, `below` being how many the other chain has sent |
| `endorsed(chain)` | The endorsed channel of a chain, if any |
| `nextSeq(fromChain, channel)` | The lowest number not delivered |
| `sent(toChain)` | How many messages this chain has sent to that chain |

`channel` is optional where a chain is named: without it, the endorsed
channel of the chain, else its only channel. Once a message is taken,
`relay` keeps nothing of it but that it was delivered: `message` and
`taken` cannot say who sent it or what it held.

## What a delivery costs

Measured in the tester (`the_cost_of_a_delivery` in
`test-service/echo/src/tests.rs`, which prints it): one message of 64
bytes delivered by one `deliver`, to a service with nothing waiting. One
run on a busy machine: the times of the two sizes differ by less than
either varies.

| Delivered-row size | Bytes stored by the first delivery in a row | By each later one | `deliver` action, microseconds (least, middle of 47) | Bytes of delivered-row kept for good, per message |
|---|---|---|---|---|
| 1024 bits | 926 (the row: 355) | 571 | 54.6, 73.6 | 0.35 |
| 4096 bits (built) | 1310 (the row: 739) | 571 | 67.1, 81.4 | 0.18 |

The 571 bytes are the inbox row and the count row: the same for both
sizes, and the inbox row is removed when the message is taken. The
delivered-row is never removed, so it is what a channel costs for good:
4096 bits halves it, for a first delivery in each row that stores 384
bytes more and a rewrite of 512 bytes in place of 128 on every delivery.

## Testing a service that uses relay

A test cannot put a message in `relay`'s inbox without a proof. The crate
`relay-testing` (`packages/user/Relay/testing`) carries real messages
between tester chains in one test process: a real `send`, the real proofs
as claims of the transaction checked by `verify-rly`, a real `checkpoint`
and `deliver`. The message is then in your service's inbox on the other
chain, and the test pushes your service's own action, which calls `take`.

```toml
[dev-dependencies]
relay-testing = { path = "../../Relay/testing", version = "0.29.0" }
relay-pkg = { path = "../../Relay", version = "0.29.0" }
merkle-pkg = { path = "../../Merkle", version = "0.29.0" }
```

The tests must be in a crate that has a `#[psibase::service]`: the
tester's database functions are linked through it. Name `Merkle` and
`Relay` among the test's packages, and depend on their package crates as
above: otherwise the default set's are installed.

```rust
use relay_testing::{carry, register, TestChain};

#[psibase::test_case(packages("Merkle", "Relay", "MyPackage"))]
fn it_crosses(_chain: psibase::Chain) -> Result<(), psibase::Error> {
    let a = TestChain::boot(1, &["MyPackage"]);   // TestDefault, Merkle, Relay and MyPackage; a keyed producer; BFT
    let b = TestChain::boot(2, &["MyPackage"]);   // another key: another chain id
    a.new_account(ALICE)?;
    b.new_account(ALICE)?;
    let a_on_b = register(&b, &a, ALICE)?;        // b accepts messages from a: the channel
    // An action of yours that calls relay.send(b.id, ...), pushed as usual:
    my_service::Wrapper::push_from(&a.chain, ALICE).send_it(b.id).get()?;
    let block = a.head();                         // a pusher finishes its block: the message's block is the head
    a.produce_to(a.checkpoint_after(block));      // the message's checkpoint: every 4 blocks here
    let delivered = carry(&a, &b, a_on_b, ALICE)?; // the numbers delivered: each waits in its service's inbox on b
    // An action of yours that calls relay.take(a_on_b, seq), pushed as usual:
    assert!(my_service::Wrapper::push_from(&b.chain, ALICE).receive(a_on_b, delivered[0]).get()?);
    Ok(())
}
```

| | |
|---|---|
| `TestChain { chain: psibase::Chain, key, id: ChainId }` | `chain` is an ordinary tester chain: push to it as usual |
| `TestChain::boot(seed, packages)` | A chain of its own, not the test's `chain` argument. Each takes some seconds to boot |
| `a.new_account(name)` | An account that accepts any sender. Use this, not `a.chain.new_account`: see the next row |
| `a.as_producers(actions)` | A transaction signed with the producer's key. On these chains the producer has a key, so the chain's own accounts answer to it: anything sent by `producers`, `producers+3` (`relay.endorse`), `accounts`, `merkle` or `setcode` goes through this |
| `a.change_producers(seed)` | The chain's producer takes another key and the change is run to its end. A registration made after it is another channel of the same chain; a channel held from before follows the change with its next checkpoint |
| `register(on, of, by) -> ChannelId` | `of` is registered on `on` with its proof of descent |
| `carry(from, to, channel, by) -> Vec<u64>` | Delivers everything provable and not delivered, and calls no service. A message whose checkpoint block has not been produced is left: `from.produce_to(from.checkpoint_after(block))`. So is one whose service's inbox is full |
| `outcomes(&trace) -> Vec<u8>` | What `deliver` answered in a posted transaction, message by message (`relay::outcome`) |
| `a.messages(to, seqs)`, `a.checkpoint(number, held)`, `a.descent()`, `b.post(proofs, actions)` | The pieces, to alter a proof and see it refused (`test-service/echo/src/tests.rs`) |

A tester chain does not sign. The commits and block signatures a producer
makes are made by `relay-testing` with the producer's key, over the same
bytes, for the chain's real headers.

## Differences from relay.md

| | relay.md | Here | Why |
|---|---|---|---|
| `endorse`, `endorsed` | Deleted on the page, with lanes and a channel's line proposed (RL-O38) | Still here, unchanged | Waits for the owner's decision. Nothing in the inbox, `take` or the delivery record depends on endorsement |
| `lines(chain)` | A query | Not built | The same |
| `channel`, `chainId` | Queries | Also actions | A service cannot read `relay`'s tables |
| A channel's row | Name, consensus, changes | And `endorsed`, `anyOneProducer`, `descentProven`, `verifiers` | The marks, and the verify services the producers' keys name |
| `message`, `messageAt`, `taken`, `notDelivered`, `nextSeq` | Not there | Queries | A page tells a waiting message from a taken one; a carrier asks what is missing |
| Verify services across a change of producers | Checked by the local service of the same name and code | A change after which the producers' keys use a service, or a version of one, the set before did not is refused | A claim does not carry the list. Open on the page (RL-O33) |
