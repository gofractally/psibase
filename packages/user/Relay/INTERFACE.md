# The relay service's interface

gofractally/psibase#2448. What a calling service, a carrier and a page
need. The specification is the design book's `services/relay.md`; where
this package differs from it, the difference is listed under
[Differences from relay.md](#differences-from-relaymd).

`relay` carries a message from a service on one chain to a service on
another. On the sending chain a service calls `relay.send`. On the
receiving chain `relay` accepts the message on a proof, records the
delivery once, and calls `onMessage` on the service the message names.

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
| `toService` | The service whose `onMessage` is called there |
| `payload` | At most 1024 bytes. `relay` does not read it |
| `days` | How long the sending chain keeps the proof, 1 to 30 |
| Returns | `seq`: the message's number among those from this chain to `toChain`, from 0 |
| `fromService` | Is the caller of `send`, set by `relay`. A caller cannot name another |

**Sending needs no channel and no registration.** It needs the chain id
and keeps one counter per chain id. A message is tied to a channel only
where a receiving chain proves it on one. So for a service that both sends
and receives, the choice of channel matters where it receives (inside
`onMessage`) and where it decides what a chain id means to it (which
vault): not in `send`.

## Receiving

A receiving service has an action of this name and these arguments. There
is no trait. `relay` calls it; nothing else should be able to.

```rust
// Rust: declared in the `relay` crate as relay::receiver (wrapper relay::Receiver)
#[action]
fn onMessage(channel: ChannelId, fromChain: ChainId, fromService: AccountNumber, payload: Vec<u8>)
```

```cpp
void onMessage(ChannelId channel, ChainId fromChain, psibase::AccountNumber fromService, std::vector<char> payload);
```

**A receiving service accepts messages from a chain on exactly one
channel of it: the endorsed one, unless it has a reason of its own.**
`relay` records a delivery per channel, so a message proven on two
channels of one chain id reaches `onMessage` once on each. A service that
accepts two channels of one chain acts twice.

| The receiver must | Why |
|---|---|
| Check `get_sender() == relay` (the account `relay`) | Anyone can call an action |
| Check `channel` is the one channel of `fromChain` it accepts: `relay.endorsed(fromChain) == Some(channel)`, or one it was explicitly told to accept | `fromChain` alone does not say whose producers proved the message |
| Check `fromService` is one it accepts | Any service on the sending chain can send |
| Validate `payload` as its own type before reading it | It comes from another chain |

If `onMessage` fails, the whole transaction fails, the delivery record is
undone with it, and the same proof can be posted again. A message is
delivered at most once on a channel.

## Calls a service can make

| Action | Returns | |
|---|---|---|
| `chainId()` | `ChainId` | This chain's id |
| `endorsed(chain: ChainId)` | `Option<ChannelId>` | The channel this chain's producers endorsed for that chain id, if any |
| `channel(id: ChannelId)` | `Option<Channel>` | The channel, if there is one |

`relay` allows calls back into it while it delivers (`channel`,
`endorsed`, `chainId`, `send`).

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
    pub endpoints: Vec<String>,
    pub registrant: AccountNumber,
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
| `register(chainId, name, consensus, changes, endpoints) -> ChannelId` | Anyone | Adds a channel. The transaction carries a `DescentClaim` for that chain id, `consensus` (the consensusState now in force there) and `changes` (its count of producer changes since its first block) |
| `endorse(channel)` | This chain's producers (`producers+3`) | Marks the channel services use by default for its chain id. Once per chain id |
| `checkpoint(channel)` | Anyone | The transaction carries a `CheckpointClaim` for the channel's chain. Saves its range root, and takes its `toConsensus` and count of changes as held. One already held is skipped |
| `deliver(channel, checkpoint, messages)` | Anyone | The transaction carries an `EventsClaim` for the channel's chain and the checkpoint. `messages`: each `{ key, message }`, the event's key and bytes on the sending chain. One already delivered is skipped |
| `setEndpoints(chainId, endpoints)` | The channel's registrant | Changes the advisory addresses |

## Proofs

Every proof travels as a claim of the transaction with its claim proof
beside it, exactly where a signature travels: never as an action's
argument. `relay` reads the transaction's claims (through `transact`'s
`getTransaction`) and nothing of a proof. The node gives each claim and its
proof to the verify service `verify-rly` before the transaction runs.
`verify-rly` reads no state.

| | |
|---|---|
| A claim | `Claim { service: verify-rly, rawData: pssz(variant<CheckpointClaim, EventsClaim, DescentClaim>) }` |
| Its claim proof | `pssz(variant<CheckpointProof, EventsProof, DescentProof>)`, of the claim's kind |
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
```

**It is a partial.** A client plugin asks its own service on its own
chain and nothing else. A message's proof, its payload and whether its
block is final are on the sending chain; whether it was delivered is on
the receiving chain. So the plugin says only what the chain it is on
knows, and does not guess the rest:

| Asked on | `state` it answers | It cannot say |
|---|---|---|
| The receiving chain | `received`, or `not-received` (the message may not have been sent, may be waiting, or may be ready) | Whether it was sent, waiting or ready; who sent it; its payload |
| The sending chain | `not-sent`, or `sent` | Whether it was received, waiting or ready; its payload |

| | |
|---|---|
| `waiting`, `ready` | Never answered. A caller's view must handle `not-received` and `sent` |
| `ready_at_block`, `from_service`, `payload` | Always 0 and empty |
| Which channel | The endorsed channel of the chain, else its only one. Several and none endorsed: refused in words |
| `carry` | Submits nothing. A message already delivered here: answers. Otherwise it fails with words that say this page cannot carry yet and give the carrier program's command for the channel: `carry <a stored address of the sending chain> <the address of this network> --as <the account> --channel <hex> --once` |

### How a page's carrier would reach the other chain

FACTS.

| | |
|---|---|
| The client host | Gives a plugin queries of its own service on its own network, transactions of its own service, tables, files. No call takes a host name: it has no reach to another network (`rust/psibase_client_plugin/src/host.rs`) |
| The supervisor's pages | `connect-src 'self' blob: {{root}} *.{{root}} ws://x-events.{{root}} wss://x-events.{{root}}` (`packages/user/Supervisor/postinstall.json`): the browser blocks a fetch to another network's host. The policy is a fixed text given at install: it cannot follow relay's stored endpoints |
| The other chain's node | Answers `relay+1` and `merkle+1` to any origin (`Access-Control-Allow-Origin: *`), with no session |
| The node | Can make outward requests for a node-local service (`x-http.sendRequest`; `packages/local/XProxy` uses it for origin servers its admin names) |
| `setEndpoints` | Changes the addresses of every channel of a chain id that the caller registered, endorsed or not, at any time |

PROPOSED, not built, the owner's to decide.

| | |
|---|---|
| The user's own node fetches | A node-local service with one route: a GraphQL POST for `relay` or `merkle` of a chain id, sent to a stored address of that chain's ENDORSED channel, with the content type and body and nothing else (no cookie, no token, no session, no redirect followed), the answer capped at 1 MiB. Refused to a visitor with no session, and rate-limited. The supervisor's policy does not change |
| The host call on it | `other_chain_query(chain, service, request) -> bytes`, for the relay app's plugin alone, and only inside a call a page started |
| What comes back | Untrusted bytes. The plugin takes claims and proofs out of them and submits them in relay's own transaction (`submit_with`); `verify-rly` and `relay` check them on chain. A lying address can make a delivery fail or wait. It cannot deliver, alter or repeat a message |
| Who sets an endorsed channel's addresses | This chain's producers: `endorse` would take the addresses they approve, and `setEndpoints` on an endorsed channel would be theirs alone. Otherwise a registrant, who may be anyone, steers every user's fetch |
| Not proposed | Widening the supervisor's `connect-src`; a general fetch in the host |

Until then the carrier program (`carrier/`) carries, from a person's
machine, on any channel.

## Queries

`relay+1`, at host `relay.<root>`, path `/graphql`. Public: no session.
Hashes and chain ids are hex; a `seq` is decimal text.

| Query | Gives |
|---|---|
| `chainId` | This chain's id |
| `chains { channel chain start name consensus changes endorsed anyOneProducer descentProven endpoints registrant nextSeq }` | The registered channels |
| `knownSet(chain, channel) { channel consensus changes }` | The consensus held for a chain, and the changes followed |
| `hasCheckpoint(chain, number, channel)` | Whether that checkpoint's range root is held |
| `delivered(channel, seq)` | Whether the message has been delivered on the channel |
| `endorsed(chain)` | The endorsed channel of a chain, if any |
| `nextSeq(fromChain, channel)` | The first number not delivered: what a carrier fetches next |
| `sent(toChain)` | How many messages this chain has sent to that chain |

`channel` is optional: without it, the endorsed channel of the chain, else
its only channel.

## Testing a service that uses relay

A test cannot make `relay` call `onMessage` without a proof, and a test
service that calls `onMessage` is not `relay`. The crate `relay-testing`
(`packages/user/Relay/testing`) carries real messages between tester
chains in one test process: a real `send`, the real proofs as claims of
the transaction checked by `verify-rly`, a real `checkpoint` and `deliver`.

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
    let delivered = carry(&a, &b, a_on_b, ALICE)?; // the numbers delivered; your onMessage has run on b
    Ok(())
}
```

| | |
|---|---|
| `TestChain { chain: psibase::Chain, key, id: ChainId }` | `chain` is an ordinary tester chain: push to it as usual |
| `TestChain::boot(seed, packages)` | A chain of its own, not the test's `chain` argument. Each takes some seconds to boot |
| `a.new_account(name)` | An account that accepts any sender. Use this, not `a.chain.new_account`: see the next row |
| `a.as_producers(actions)` | A transaction signed with the producer's key. On these chains the producer has a key, so the chain's own accounts answer to it: anything sent by `producers`, `producers+3` (`relay.endorse`), `accounts`, `merkle` or `setcode` goes through this |
| `register(on, of, by) -> ChannelId` | `of` is registered on `on` with its proof of descent |
| `carry(from, to, channel, by) -> Vec<u64>` | Everything provable and not delivered. A message whose checkpoint block has not been produced is left: `from.produce_to(from.checkpoint_after(block))` |
| `a.messages(to, seqs)`, `a.checkpoint(number, held)`, `a.descent()`, `b.post(proofs, actions)` | The pieces, to alter a proof and see it refused (`test-service/echo/src/tests.rs`) |

A tester chain does not sign. The commits and block signatures a producer
makes are made by `relay-testing` with the producer's key, over the same
bytes, for the chain's real headers.

## Differences from relay.md

| | relay.md | Here | Why |
|---|---|---|---|
| Registration | `register(chainId, name, producers, changes, endpoints)` checks the chain of changes | `register(chainId, name, consensus, changes, endpoints)`, and the chain of changes is a claim proof: `DescentClaim` / `DescentProof` | `relay` reads claims only |
| `endorsed`, `channel`, `chainId` | Queries | Also actions | A service cannot read `relay`'s tables |
| A channel's row | Name, consensus, changes, endorsed, addresses | And `anyOneProducer`, `descentProven`, `registrant`, `verifiers` | The marks relay.md asks for, who may change the addresses, and the verify services the producers' keys name |
| Verify services across a change of producers | Checked by the local service of the same name and code | A change after which the producers' keys use a service, or a version of one, the set before did not is refused | A claim does not carry the list. Open on the page (RL-O33) |
| How far ahead a message may be delivered | No bound | Less than 65,536 past the first number not delivered | It bounds the delivery record's row |
