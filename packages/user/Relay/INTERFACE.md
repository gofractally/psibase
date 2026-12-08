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
| `register(chainId, name, producers, changes, endpoints) -> ChannelId` | Anyone | Adds a channel. `producers`: the pssz bytes of the other chain's `JointConsensus` |
| `endorse(channel)` | This chain's producers (`producers+3`) | Marks the channel services use by default for its chain id. Once per chain id |
| `checkpoint(channel)` | Anyone | The transaction carries a `CheckpointClaim` for the channel's chain. Saves its range root. One already held is skipped |
| `deliver(channel, checkpoint, messages)` | Anyone | The transaction carries an `EventsClaim` for the channel's chain and the checkpoint. `messages`: each `{ key, message }`, the event's key and bytes on the sending chain. One already delivered is skipped |
| `setEndpoints(chainId, endpoints)` | The channel's registrant | Changes the advisory addresses |

A claim is `Claim { service: verify-rly, rawData: pssz(RelayClaim) }`
with `RelayClaim = variant<CheckpointClaim, EventsClaim>`; its claim proof
is the pssz of a `CheckpointProof` or an `EventsProof` (`relay_core`).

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
service that calls `onMessage` is not `relay`. So the Relay package's
test crate carries a real message between two tester chains in one test
process: a real `send` on one, a real proof, a real `checkpoint` and
`deliver` on the other. It is being built; this section will name the
function when it is pushed. Until then a service's own tests can stand in
for `relay` with a test service that offers `send`, `chainId`,
`endorsed` and `channel` with the signatures above, and calls
`onMessage` with a channel.

## Differences from relay.md

| | relay.md | Here | Why |
|---|---|---|---|
| The verify service's account | `verify-relay` | `verify-rly` | `verify-relay` is not a valid account name: it does not fit an account number |
| Telling the two claims apart | Not said | `rawData` is the pssz of `variant<CheckpointClaim, EventsClaim>` | A claim must say which it is |
| `EventPath` | `event`, `partition`, `siblings` | And `count`: the leaves in the partition's tree | The tree's root does not commit to the number of leaves (events.md PB-E-O30, open), and a path cannot be folded without it. A wrong count makes the path fail |
| `endorsed`, `channel`, `chainId` | `endorsed` is a query | Also actions | A service cannot read `relay`'s tables |
| A channel's row | Name, consensus, changes, endorsed, addresses | And `anyOneProducer`, `descentProven`, `registrant`, `verifiers` | The marks relay.md asks for (RL-O14, RL-O13), who may change the addresses, and the verify services' code hashes the consensus names |
| How far ahead a message may be delivered | No bound | Less than 65,536 past the first number not delivered | It bounds the delivery record's row |
