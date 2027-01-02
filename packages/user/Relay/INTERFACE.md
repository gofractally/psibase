# The relay service's interface

gofractally/psibase#2448. What a calling service, a carrier and a page
need. The specification is the design book's `services/relay.md`; where
this package differs from it, the difference is listed under
[Differences from relay.md](#differences-from-relaymd).

`relay` carries a message from a service on one chain to a service on
another, AND NEVER SEES THE MESSAGE. A sending service gives it the hash
of a body; `relay` asserts, in one merkle event, that this service sent a
message with that body hash to that service, to live until a stated
time. On the receiving chain the service the message is for calls
`relay.accept` in the transaction that carries the proof, is handed the
body by whoever calls it, and checks the body against the hash. `relay`
calls no service, keeps no message, and nobody waits on anybody: there is
no order, no inbox and no limit. A message that expires unaccepted is
voided, once, and its sender is told.

## Types

| | |
|---|---|
| `ChainId` | 32 bytes: the id of a chain's first block |
| `ChannelId` | 32 bytes: `sha256(pssz((chainId, the consensusState registered with)))`. One registration of a chain on this chain |
| `Record` | `{ fromChain, toChain, seq: u64, fromService, toService, expires: i64, bodyHash }`: what relay asserts of one message. 129 bytes for every message today (one byte that says how many bytes of members follow, then 128). NOT SETTLED: whether a record also names the channels it counts on is open, and the type is closed only after that decision; `relay-core`'s test pins the bytes as current |
| `Voided` | `{ seq: u64, bodyHash }`: the body of a void's notice. A closed type: its pssz is exactly 40 bytes, the number least significant byte first, then the hash, with no size before them |
| What is hashed | A record's leaf, and anything else said to be a hash of a record, is over its pssz bytes INCLUDING the first byte (0x80). A notice's `bodyHash` is over the 40 bytes of its `Voided` |

```rust
relay::Wrapper::call().send(...)      // Rust: the crate `relay` (packages/user/Relay/service)
relay_core::{Record, Voided, CheckpointClaim, EventsClaim, VOID_WINDOW, MAX_DAYS}
```

## The times

| | | |
|---|---|---|
| A message's life | 1 to 22 days, asked at `send` | `expires` = the SENDING chain's block time at `send` + the days, written in the record |
| The void window, W | 7 days (`VOID_WINDOW`), a constant of relay | From `expires`, a message that was not accepted can be voided for this long |
| The clock margin | 1 day (`CLOCK_MARGIN`) | How much longer again the sending chain keeps the proof: the two chains' clocks are not one clock |
| What the sending chain keeps | The proof, for the days + 7 + 1 | So days + 8 is at most 30, which is the most the merkle service keeps a proof: hence 22. W must also stay inside what nodes keep of block commits by default (`confirm-retention`, 30 days) |
| THE CLOCK THAT DECIDES | The RECEIVING chain's block time, for both | accept: `now < expires`. void: `expires <= now < expires + W`. Neither, and the record droppable: `now >= expires + W` |

## Sending

```rust
fn send(toChain: ChainId, toService: AccountNumber, bodyHash: Checksum256, days: u16) -> u64
```

| | |
|---|---|
| Who may call | Any service. `fromService` in the record is the caller, set by relay |
| `bodyHash` | The SHA-256 of the message's body. The body is NOT given: there is no limit on its size, and nothing of it is in the merkle index |
| The answer | The message's number among those from this chain to `toChain`, from 0 |
| THE BODY IS THE SENDING SERVICE'S TO KEEP | A carrier needs it to have the message received. The convention: the sending service's own query answers `relayBody(toChain: hex, seq: decimal text) -> hex or null`, to anyone. A service that does not serve a body has sent a message that cannot be received: it expires, is voided, and the service is told |
| What may come back | A notice that the message was voided ([The notice](#the-notice)). A sending service therefore also RECEIVES (below), and declares its channel for the other chain |
| Needs | No channel and no registration |

## Receiving

A receiving service has ONE action of ONE shape, so that any carrier can
call any service (`test-service/echo` is the example):

```rust
fn receive(channel: ChannelId, checkpoint: Option<CheckpointClaim>, events: EventsClaim, record: Record, body: Vec<u8>)
```

and in it, in this order:

```rust
let Some(record) = relay::Wrapper::call().accept(channel, checkpoint, events, record) else { return /* processed already */ };
check(sha256(&body) == record.bodyHash);     // THE SERVICE'S OWN CHECK
// ... act on the body ...
```

```rust
fn accept(channel: ChannelId, checkpoint: Option<CheckpointClaim>, events: EventsClaim, record: Record) -> Option<Record>
fn listen(fromChain: ChainId, channel: ChannelId)
fn listening(service: AccountNumber, fromChain: ChainId) -> Option<ChannelId>
```

| | |
|---|---|
| `listen` | A service declares, for itself, the ONE channel it hears a chain on. A message of that chain for it is accepted, and voided, on that channel and no other. The same channel again does nothing and is not an error; another channel for a chain already declared is refused (it cannot be changed yet). A service that has declared none receives nothing and has nothing voided |
| `accept` answers the record | When the caller is `record.toService`; `channel` is the caller's declared channel; the claims' digests are claims of the transaction for `verify-rly`; the record's leaf, computed by relay, is among the events claim's leaves; this chain's block time is before `record.expires`; and no record is held for it |
| `accept` answers nothing | ONLY when every check above passed and a record is held for this message under this channel: it was accepted or voided before. Not a failure, and nothing changes: a transaction that receives and then does more goes through when somebody received a block earlier |
| `accept` fails | A wrong caller, a wrong channel, a claim missing or not the transaction's, a record not proven, an expired message. Never answered as "nothing" |
| THE BODY CHECK IS THE SERVICE'S | relay answers a record: that the sending service sent a message with this body hash. The body came from the caller. A service that does not require `sha256(body) == record.bodyHash` acts on whatever it was handed, with a true record beside it, and the true message is spent (`the_body_is_checked_by_the_service_that_receives` shows it) |
| If the service fails after `accept` | Its transaction is undone: the message is not processed, and the same proof is accepted later. Nobody else's message is touched. A service that ALWAYS fails for a message never receives it: it expires and is voided. So a receiving service that always fails turns every transfer to it into a void |
| `checkpoint` | The claim of the checkpoint the events claim stands under. Left out when relay already holds that checkpoint's range root on the channel (an earlier accept, void or `checkpoint` under it left it) |
| Notices | Come through the same `receive`: a record whose `fromService` is `relay`. See below |

## A message that expires: void, and the notice

```rust
fn void(channel: ChannelId, checkpoint: Option<CheckpointClaim>, events: EventsClaim, record: Record)
fn notify(channel: ChannelId, seq: u64)
```

| | |
|---|---|
| `void` | Anyone may call; it is not the receiving service's to refuse; it needs no body. The record is checked against its proof EXACTLY as `accept` checks it, on the declared channel of `record.toService`: a void is made only of a message the other chain's relay really sent. Allowed only when `expires <= now < expires + W`. Refused if a record is held (accepted, or voided already). A notice is never voided |
| What it does | Records the message as processed, keeps for good that it was voided (who sent it, its body hash), and sends the notice |
| After the window | The message is neither accepted nor voided, for good. A sender with no account on the receiving chain cannot void for itself: anyone who has one there may |

### The notice

| | |
|---|---|
| What it is | An ordinary message from `relay` on the voiding chain to the service that sent the voided message, on the chain it was sent from. It lives 22 days |
| How it is told from a transfer | `record.fromService == relay`. That member is set by the sending chain's relay from its caller, never by the caller, and relay sends in its own name only for a notice: NO SERVICE CAN SEND A MESSAGE THAT READS AS A NOTICE |
| Its body | The pssz of `Voided { seq, bodyHash }`: the voided message's number (from the home chain to the voiding chain) and its body hash; 40 bytes. relay keeps no body: ANYONE REBUILDS IT (`Voided::body()`), and the service that is told is handed it like any body and checks it against the notice's `bodyHash`. The voiding chain is the notice's `fromChain` |
| What the home service does | Receives it through its `receive`, finds what it sent under (that chain, `seq`) with that body hash, and undoes it. IT REFUNDS ONLY ON A PROVEN NOTICE, never on its own clock: the receiving chain's clock is the one that decided |
| A notice that expired uncarried | `notify(channel, seq)` on the voiding chain sends it again, any number of times. So THE HOME SERVICE KEEPS ITS OWN RECORD of what it has undone: relay delivers each notice |

## What relay keeps

NO BYTE OF ANY PROOF, AND NO BYTE OF ANY BODY, IS EVER WRITTEN TO STATE
(`state_holds_claims_and_no_proof` reads every row and asserts it). What
is kept comes from claims and from records.

| Table | Key | Value | Dropped |
|---|---|---|---|
| Channels | channel | The chain, the consensus it was registered with and the consensus now held (hashes), the count of changes followed, the verify services its producers' keys name | Never |
| Sent | chain | The next number for it | Never |
| Checkpoints | channel, checkpoint block | The range root, FROM THE CLAIM, and when to drop it | 30 days after it was saved (as long as a message under it can be accepted or voided); two are dropped for each one saved |
| Processed | expires, channel, seq (ONE row, no index: whoever looks one up holds the record, which has its expiry; and the rows lie in the order they expire) | Nothing more | Once `expires + W` has passed; two are dropped for each one written, oldest expiry first |
| Voided | channel, seq | Who sent the message, its body hash: 40 bytes each way | Never: `notify` needs it. One a voided message |
| Listen | service, chain | The channel | Never |

| Cost | |
|---|---|
| A processed record | One row, with no index: 165 billed bytes a message (a key of 59 bytes and a value of 49, on the node's curve, gofractally/psibase#2509), until `expires + W`, refunded to whoever's transaction drops it |
| An accept, measured | The first under a checkpoint stores 777 bytes (the checkpoint's two rows, 196 and 135, beside the rest) and a later one 446, of which 281 are rly-echo's own row (164 bytes of key and value) and 165 relay's record (the bytes are the rows' lengths on the node's curve, worked out from the run that measured 1,060 and 548 under the earlier figure, not measured again); the `accept` action took 57 to 78 microseconds for a later one in the tester, one run (`the_cost_of_an_accept`) |
| The record on the sending chain | 129 bytes in the merkle index whatever the body: against 110 bytes and the payload before (so 1,134 for a full payload). The body is the sending service's own row |

## Actions for carriers and people

| Action | Who | |
|---|---|---|
| `register(chainId, claim: DescentClaim) -> ChannelId` | Anyone | Adds a channel, UNNAMED: what the chain calls itself is proven afterwards (`setName`), never given by whoever registers. `claim`: that the chain `chainId` has the consensus `claim.consensus` in force after `claim.changes` changes of producers since its first block. The transaction carries the claim's digest |
| INTERIM (`ENDORSE.md`) | | THE FIRST CONNECTION TO A NETWORK IS THE ONE USED: `register` marks the first channel of a chain id as the one this chain uses for it (`endorsed`), when its producers are not crash-tolerant, in the block of the registration. No producers' action. `endorse` is needed only where the first did not qualify, and endorsing the one in use again does nothing. It goes when the channels are rebuilt (`CHANNEL-DESIGN.md`, revision 9: no channel is "the" channel of a network) |
| `setName(channel, checkpoint: Option<CheckpointClaim>, events: EventsClaim, serial, time, name, profile)` | Anyone | Sets what the channel's chain calls itself, on a proof: see [What a channel is called](#what-a-channel-is-called) |
| `checkpoint(channel, claim: CheckpointClaim)` | Anyone | Takes a checkpoint with no message: how a channel's held consensus is brought current with its chain's changes of producers when nothing is being accepted |
| `endorse(channel)` | This chain's producers (`producers+3`) | Marks the channel services use by default for its chain id. Once per chain id. (Unchanged; what replaces it is open) |
| `void`, `notify` | Anyone | Above |
| `chainId()`, `channel(id)`, `endorsed(chain)`, `listening(service, chain)` | Any service | What a service cannot read from relay's tables |

## What a channel is called

By what the chain it follows calls itself, proven through the channel
(`BRAND.md` has the reasons). Two things are known of a channel and a page
shows both: this attested name, and the DNS name the user reaches that
chain at (the plugin's provider).

| | |
|---|---|
| The requirement on the other chain | The Branding service, a system service under the account `branding` (as `relay` is `relay`). It is in DevDefault, ProdDefault and PrivDefault today, and not in Minimal or the tester's set. A chain without it proves no name and its channels stay unnamed. The Branding package depends on the Merkle package, which every boot set has today |
| The name event | Emitter `branding`, key the four bytes `name`, value the pssz of `NameEvent { serial: u32, time: i64, name: String, profile: bytes }`: a count of these events on that chain from 1; the emitting block's time in seconds BY THAT CHAIN'S OWN CLOCK; the name, an account name (at most 10 bytes); and the CONTENT ID OF THE CHAIN'S PROFILE DOCUMENT, 36 bytes (one raw chunk: `01 55 12 20` and the SHA-256 of the document), empty for none. The document is pjson, at most 16 KiB, in that chain's content store (`ipfs`), and says what the chain says of itself: a display name, a description, an icon (by content id), links (`../Branding/PROFILE.md`, a public format). `branding.setProfile` / `setProfileJson` change it and emit the event again |
| When it is emitted | When the name is set (`branding.setNetworkName`); and on `branding.publishName()`, which anyone may call but which is refused unless the name was never emitted, or the last emission is at least seven days old, or the chain's producers have changed since it (and no change is under way). A proof is kept 30 days, so a week between emissions leaves four live; and a channel registered after a change of producers can prove only what was emitted under the producers it starts from |
| `setName` | relay computes the leaf itself (emitter `branding`, key `name`, the pssz of the five) and requires it among the leaves `events` proves under a checkpoint of THAT channel, with the claims' digests in the transaction, as for `accept`. A higher serial replaces the name held. The same or a lower serial does nothing and is not a failure |
| What the channel row holds | `name` (empty: none), `profile` (the document's content id, 36 bytes, or empty), `nameSerial`, `nameTime`: from the event's value, nothing of the proof |
| `time` | Shown ("as of"). NEVER used to decide anything: the order is the serial's |
| WHAT A NAME SAYS | That this line of producers calls its chain so. NOT that the name is its alone: another channel, another chain, or a false line of the same chain can prove the same name, or a third chain's. NOT that it still is: nothing removes a name the chain has since changed and nobody has proven again |
| So a page | Says "calls itself …" with the time; and where relay+1's `sameName` for the channel is not empty it never shows the name alone, but the provider's DNS name and a short chain id with it |

## Proofs

A CLAIM IS 32 BYTES, AND WHAT IT CLAIMS IS AN ACTION'S ARGUMENT. A
transaction that stands on a proof carries three things for it:

| Where | What | Who reads it |
|---|---|---|
| The transaction's claims | `Claim { service: verify-rly, rawData: sha256(pssz(variant<CheckpointClaim, EventsClaim, DescentClaim>)) }`: 32 bytes | The node, which gives it to `verify-rly` with its proof before any action runs; and `relay`, through `transact`'s `getTransaction` |
| An argument of the action | The claim itself: `accept(channel, checkpoint?, events, record)` and `void(...)` (handed on by the receiving service's `receive`), `checkpoint(channel, claim)`, `register(chainId, name, claim)` | `relay`: it computes the digest of its argument and requires the transaction to carry exactly that claim: the service `verify-rly` and those 32 bytes. It reads nothing else of the claims |
| Beside the transaction, where a signature goes | The claim proof: `pssz(ClaimProof { claim: the variant, proof: variant<CheckpointProof, EventsProof, DescentProof> })` | `verify-rly`: it requires that the claim in the proof hashes to the transaction's claim, then checks the proof against it. It reads no state |

So everything a transaction asserts is in an action's arguments, where a
person can be shown it, and stays there after the proof is pruned.

| | |
|---|---|
| What is hashed | The pssz of the VARIANT, which begins with the index of its kind (0 checkpoint, 1 events, 2 descent): never the bare claim. A claim of one kind never has another kind's bytes, so no other byte is put before it |
| The same 32 bytes under another verify service | Prove nothing: `relay` looks for its claim under `verify-rly` only |
| What `merkle+1` gives a carrier | As before: the claim's bytes (`pssz` of the variant) and the proof's bytes. The carrier hashes the first, and packs the two together as the claim proof (`relay_core::ClaimProof::pack`) |
| What a claim costs a transaction | Measured (`the_cost_of_an_accept` prints it): a checkpoint claim is 138 bytes and with its proof 914; an events claim of one message is 105 bytes and with its proof 409. The claim is in the action's arguments and again in the claim proof; its 32-byte digest is the transaction's claim |
| The types | `relay_core` (`core/src/lib.rs`, `core/src/change.rs`): relay.md's, member for member |
| A header or a consensus inside a proof | Declared as bytes: the same bytes on the wire as the node's type in that place, read as carried and never encoded again |
| A message's key | The pssz bytes of (`toChain`, `seq`): 41 bytes: the byte 40, the chain id, the number little-endian |
| A message's leaf | `sha256(00 ‖ pssz(Leaf{emitter: relay, key, value: the pssz of the message's Record}))`, computed by `relay` from the record it is given, never taken from a carrier |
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
| | That these producers do not also produce another chain with the same keys: nothing a producer signs names its chain, so the check assumes that a producer's key is used on one chain only (gofractally/psibase#3220). Producers that use one key on two chains are at fault, as producers that sign two lines are |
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

The range tree grows by one leaf a block. `merkle` is the event indexer
the chain has registered (`transact.regEvIdx`, in the merkle package's
install script), and the chain calls `startBlock` on the registered
indexer at the start of every block. A block cannot start if that call
fails.

| Rule | |
|---|---|
| Only a registered service is called | On a chain where no indexer is registered nothing is called, and the chain's blocks start as before |
| The registered indexer must keep `startBlock` and `saveMerkle` | Replacing `merkle` with code that lacks either, while it is registered, stops the chain |
| An indexer is told when it is registered and when it is replaced | `transact.regEvIdx` calls `indexerSet(true)` on the account it names and `indexerSet(false)` on the one it replaces, where that one has code. A refusal fails the registration. A replaced `merkle` takes no event |
| `startBlock` cannot fail on any state | It requires no row to exist or to be well formed, no number can overflow, and a row it cannot read is treated as absent |
| Cost | `merkle.startBlock` reads three rows (the status row, the range length, the range now growing) and in a range with no merkle event writes nothing |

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

`relay`'s `/client/client-plugin.wasm` (`client-plugin/`, interface crate
`relay-client-api`): the carrying interface `relay.carrier`, which another
app's plugin asks through the broker.

```rust
fn carried(from_chain: Vec<u8>, to_chain: Vec<u8>, seq: u64) -> Carried;      // { state, ready_at_block, from_service, body_hash, expires }
fn prove_into(from_chain: Vec<u8>, seq: u64, channel: Option<Vec<u8>>) -> Proven;   // { state, channel, checkpoint: Option<bytes>, events: bytes, record: bytes }
fn prove_from(proof: Vec<u8>, channel: Option<Vec<u8>>) -> Proven;
fn export_proof(to_chain: Vec<u8>, seq: u64, changes_known: u32) -> Vec<u8>;
fn own_claim() -> Vec<u8>;
fn channel_with(chain: Vec<u8>, consensus: Vec<u8>) -> Option<Vec<u8>>;
fn described(from_chain: Vec<u8>, channel: Option<Vec<u8>>) -> Described;   // { channel, chain, name, profile, name_time, same_name, provider }
fn set_name(from_chain: Vec<u8>, channel: Option<Vec<u8>>);
fn networks(first: u32, after: Option<Vec<u8>>) -> Networks;               // { rows: [Network], more }
fn network(channel: Vec<u8>) -> Option<Network>;
fn network_at(address: String) -> Reached;                                 // { address, chain, networks }
fn need(address: String, back: String) -> Network;                         // another app: a connection is needed; `needs-user` where there is none
fn wanted(request: String) -> Wanted;                                      // relay's own page: { id, asker, address, made }
fn offered(claim: Vec<u8>, name: Option<Vec<u8>>) -> Offered;              // relay's own page: { chain, this_network, channel: Option, name, profile, changes, any_one_producer }
fn connect(claim: Vec<u8>, name: Option<Vec<u8>>, provider: String) -> Linked;   // relay's own page: { channel, chain, held, named, name, profile }
fn finish(request: String) -> Back;                                        // relay's own page: closes the request and returns the person
fn profile(channel: Vec<u8>) -> Profile;                                   // { id, document: pjson bytes, json: text, name, description, icon, about, links: [{label, url}] }: fetched and checked against the proven id
fn logo(channel: Vec<u8>) -> Logo;                                         // { image: bytes, content_type }: the icon the verified document names
fn keep_profile(channel: Vec<u8>) -> Kept;                                 // relay's own page: { profile, icon }: stores both in this chain's content store
fn connected(channel: Vec<u8>) -> Connected;                               // { registered_by, registered_time, endorsed_time: Option }
fn register_from(claim: Vec<u8>) -> Registered;                   // { channel, chain, held }
fn export_name(changes_known: Option<u32>) -> Vec<u8>;                     // on the chain that is named
fn set_name_from(name: Vec<u8>, channel: Vec<u8>) -> Named;       // { held, serial, time, name, profile }
fn void(from_chain: Vec<u8>, seq: u64);
fn notify(from_chain: Vec<u8>, seq: u64);
fn provider(chain: Vec<u8>) -> String;            // the root host entered for the chain; empty: none
fn set_provider(chain: Vec<u8>, root: String);    // empty root: removes it
```

IDS AND HASHES ARE BYTES in this interface, in and out: a chain's id, a
channel's id and a consensus are 32 bytes each, and a claim or a proof is
its packed bytes. Nothing here takes or gives hex text; a page turns an id
into hex only where it shows it to a person. (Inside, the plugin's reads
of `relay+1` and of another chain's provider are GraphQL, where an id is
hex text in the query and in the answer: that is the one place it is
turned. What goes into a transaction, actions and evidence, is binary.)

`networks` is every channel registered here, a page of at most 100 at a
time in the order of the channels' ids: the chain's own list, the same for
every user and device (`relay+1`'s `networks`).


| | |
|---|---|
| `prove_into` | AS THE WALLET ADDS A PAYMENT TO ANOTHER APP'S TRANSACTION. The calling app's plugin opens a transaction and then asks (no handle is passed: the client knows the transaction by who asked). This plugin fetches the message's claims and proofs from the provider of `from_chain`, attaches the evidence to that transaction in relay's name (each claim's 32-byte digest for `verify-rly`, relay's own verifier, with the claim and its proof), and answers the channel, the claims and the record. The caller adds ITS OWN service's `receive(channel, checkpoint, events, record, body)` and submits. NO BODY IS ANSWERED: the caller has it from its own side |
| Whose message | The calling app's: the service is the app whose plugin calls, by the broker's word. A message for another service is refused |
| Which channel | The one the caller names; else the one its service listens on; else the one this chain endorsed for that chain; else `no-channel`. A PROOF NEEDS NO DECLARATION: a service may call `relay.listen` in the very action that accepts, so a first receive from a chain is one transaction. The chain refuses an accept on any channel but the service's declared one |
| `described` | The channel as a page shows it: what its chain calls itself (`name`, empty if nothing is proven), when that was said (`name_time`), the other channels holding the same name (`same_name`), and the provider's DNS name the user entered for that chain. This chain's word and the user's own entry; nobody outside is asked |
| `set_name` | Fetches the other chain's name event and its proof from the provider and submits relay's own `setName`. Nothing is sent when the channel already holds that event or a later one. `not-ready:` when no name can be proven on the channel yet |
| `void`, `notify` | relay's own actions: the plugin submits them itself, with their proofs. For any service's message, on the channel that service listens on |
| `carried` | On the receiving chain: `received` or `voided` (this chain's word, under the calling app's channel); else, with a provider, `not-sent`, `waiting` (with `ready_at_block`), `ready`, `expired` (it can be voided), `lost`, BY THIS CHAIN'S CLOCK; else `not-received`. On the sending chain: `not-sent` or `sent` |
| A provider | The root host of a network that runs the other chain (`example.org`, `example.org:8443`), typed by the user once per chain. Kept by the plugin on the device, for the signed-in user and FOR THE APP WHOSE PAGE ENTERED IT. `relay` on the chain keeps no address |
| The hosts asked | TWO: `relay.<root>` and `merkle.<root>`, through the host's `outside` call (gofractally/psibase#2456). The user's list matches a host exactly, so each is its own entry, for (the app whose page asks, `relay`, the host) |
| A host not on the list | `not-allowed: <host> is not on your list of outside hosts for <app> through relay…`: names the host and says there are two |
| What comes back | NOT TRUSTED. An answer that is another chain's, another message's record than the one asked for, or a claim about another chain is refused in words and nothing is attached |
| Failures | THE TEXT BEGINS WITH THE KIND AND A COLON, and that is what a caller matches: `not-allowed: …` (the host's own kind), `no-provider: …`, `no-channel: …`, `not-ready: …`. The plugin library knows only its own kinds, so `Error::kind()` answers `plugin` for the last three. Any other failure is words with no kind |

The evidence is attached with the plugin library's
`SharedTransaction::evidence` (the host call `tx_prove`): each piece is
stamped by the broker with relay's app, and its verify service is checked
against relay's own package. A transaction with evidence is signed only
as the page's own app's, so the caller's transaction holds the caller's
own actions and nothing else.

### Registering and naming a network from a page: relay's own actions, and relay's rule

A page of another app (the bridge's) registers a network here and names
its channel in ONE transaction, with nothing fetched from a provider. The
other network's page gives it two things, each asked of that network's own
relay: `own_claim()` (its claim of descent with the proof) and
`export_name()` (what it calls itself with the proof). On this side the
calling app's plugin opens a transaction and then asks (no handle is passed):

| | |
|---|---|
| `register_from(claim)` | Attaches the descent's evidence and ADDS RELAY'S OWN `register` to the caller's transaction. Answers the channel (which the registration will make), the chain, and `held`: the channel is here already and nothing was added |
| `set_name_from(name, channel)` | Attaches the evidence of the name (the root's claim unless this chain holds that root on the channel, and the leaf's) and ADDS RELAY'S OWN `setName`. The channel may be the one `register_from` just answered, registered by the same transaction. `held`: the channel holds that name event or a later one and nothing was added. `not-ready:` when the proof starts from another consensus than the channel holds |
| `export_name(changes_known)` | On the chain that is named: `relay+1`'s `exportName`. Without a count: all of this chain's producer changes, which is what a channel registered with `own_claim` as it is now has followed. `not-ready:` while no name can be proven: a name is provable only under the producers that were in office when it was emitted, and `branding.publishName` emits it again |

The caller adds nothing of relay's and submits. NOBODY OUTSIDE IS ASKED,
AND NO PERSON IS ASKED. The actions are added with the plugin's word that
no question is needed (`SharedTransaction::add_allowed`), and that word
rests on RELAY'S OWN RULE, which the plugin consults before each
(`needs_no_person` in `client-plugin/src/lib.rs`):

- `register` and `setName` move nothing of the signer's and change
  nothing that is the signer's;
- anyone may send either, and the proof decides, not the sender: an
  unproven claim fails the transaction, a proven one says the same
  whoever carries it. Registering endorses nothing, and no service hears
  a channel it has not declared itself;
- what they cost is the signer's fuel, and that is bounded: at most 32 KiB
  handed over for each call, and at most 256 signatures checked for a
  claim.

So they are allowed for any calling app. No other action of relay's is
added to another app's transaction; one that needed the person would be
asked about on relay's own page, never by the host.

### Networks belong to relay's own page; another app asks for one

Which networks this chain is connected to is relay's to show and relay's
to change. Another app (the token bridge) reads them and, where one is
missing, asks relay for it; it never connects one itself.

| | |
|---|---|
| `networks`, `network`, `connected`, `described` | Read by any app's plugin or page: the list, one network, when and by whom it was connected. This chain's word, the same for every user and device |
| `profile(channel)`, `logo(channel)` | WHAT A NETWORK SAYS OF ITSELF, for any app's page. The profile's content id is the channel's (proven with the name); the icon's id is the `icon` member of the verified document. Each is looked for (a) in THIS chain's own content store, through `relay+1` (no call outside: content is named by its hash, whoever stored it), then (b) at the network itself, `GET https://ipfs.<address>/ipfs/<id>` with the address this device has for the chain (the asking app's entry, else relay's own), through the host's `outside` call: that host must be on the person's list for the app whose page asks (`not-allowed:` names it). At most 16 KiB (document) and 32 KiB (icon), and only bytes whose content id is the one proven or named are answered. `profile` gives the pjson bytes, the same as JSON text, and the members pages read; `logo` gives the image and its kind, read from its own first bytes. NOTHING IS KEPT by the plugin. (b) answers nothing against a node that lets no visitor read without a session: the `ipfs` host is not public today |
| `keep_profile(channel)` | Relay's own page only, one press: the verified document and the icon it names are stored in THIS chain's content store by relay's own action (`relay.keep`, which checks each against its id), in relay's own transaction; the person's account pays for the storage. From then on every device reads them here, and `relay+1`'s rows carry the display name, description and icon id. What is here already is not sent again |
| `network_at(address)` | The network at an address (a root host, as after the `@` of `bob@example.org`): which chain answers there, by its own relay's word, and this chain's connections to it. Asked outside only where this device has no entry for that address; `not-allowed:` names the host to put on the list |
| `need(address, back)` | ANOTHER APP'S ASK. A connection exists: it is answered (the endorsed one first). None exists: relay's plugin writes the request down (who asked as the broker stamped it, the user, the address, the path to return to), asks the client for relay's own page (`present("add", id)`), and fails with `needs-user: relay <id>: …`. The asking app tells the person relay will ask them, sends them to relay's page with the id (in a browser on relay's own host: `/add?request=<id>&user=<account>`; in the dock relay's page comes up on top), and calls `need` again when they are back |
| `wanted(request)` | Relay's own page only: the request as written down, if it is this user's and less than an hour old. Anything else is "there is no such request here" |
| `offered(claim, name)` | Relay's own page only, read only: what the exported bytes say, for showing before anything is signed: the chain, whether it is this network itself, the channel here that already holds those producers, the name and description the name bytes carry, the count of producer changes, and whether its producers are crash-tolerant. That network's own word |
| `connect(claim, name, provider)` | Relay's own page only. RELAY'S OWN TRANSACTION, so no rule about another app's transaction is involved. The page hands over what the other network's own page exported (`own_claim`; `export_name`, or none where that network could prove no name yet: connected unnamed, not a failure); `register` and `setName` go in one transaction with the evidence; nothing to submit, nothing signed. `provider`, the root host that network is reached at, is kept for its chain on this device and serves any app's page that has entered none. Nobody outside is asked |
| `finish(request)` | Relay's own page only: closes the request and has the host return the person to the asking app at the path in the record (`dismiss`, `dismiss_to`). Where the host does not navigate, the path is answered for the page |
| A request | 128 random bits, kept on the device for an hour at most, at most 8 open for an asking app. It grants nothing: it names the record. The return path is one on the asking app's own site, read from the record, never from an address |

## Queries

`relay+1` (`query-service/`), GraphQL at `relay.<host>/graphql`, answered
to anyone with no session.

| | |
|---|---|
| `chainId` | This chain's id |
| `chains { channel chain start name profile profileHeld displayName description icon nameTime nameSerial sameName consensus changes endorsed anyOneProducer descentProven }` | The registered channels. `name`: what the chain calls itself as last proven on the channel, or null. `nameTime`: when the other chain emitted it, seconds since 1970 by its clock, decimal text. `sameName`: the other channels here that hold the same name |
| `knownSet(chain, channel)` | The consensus held for a chain on a channel, and the changes followed |
| `hasCheckpoint(chain, number, channel)` | Whether that checkpoint's range root is held |
| `listening(service, chain)` | The channel a service listens on for a chain, or null |
| `processed(channel, seq, expires) { processed voided expires }` | What is held of a message under a channel: `processed` while its record is kept; `voided` for good. With `expires` (from the message's record) the record is read directly; without it the records are looked through, at most 5,000, and beyond that it is refused |
| `voided(chain) { channel seq fromService bodyHash }` | The messages of a chain voided here: what a notice's body is rebuilt from |
| `times { now voidWindow maxDays clockMargin }` | This chain's block time and relay's fixed times |
| `sent(toChain)` | How many messages this chain has sent to that chain |
| `endorsed(chain)` | The endorsed channel, if any |
| `networks(first, after) { rows { …as chains… latestCheckpoint { number time } } more }` | The registered channels a page at a time: at most `first` (and at most 100) after the channel `after`, in the order of their ids. `more`: ask again with the last row's `channel` |
| `networksOf(chain) { …a row… }`, `network(channel) { …a row… }` | The channels of one chain (the endorsed one first, at most 100), and one channel or null |
| `connected(channel) { registeredBy registeredBlock registeredTime endorsedBlock endorsedTime }` | When one channel was registered and by whom, and when it was endorsed: one read of relay's two history events for that channel. Null where the node no longer keeps the event |
| `latestCheckpoint(chain, channel) { channel number time }` | The newest checkpoint of that chain held here (the highest number) and WHEN THIS CHAIN TOOK IT (seconds since 1970 by this chain's block time, decimal text); null when none is held. Checkpoints are kept 30 days |
| `exportName(changesKnown) { proof by number }` | What THIS chain calls itself with its whole proof (hex of the pssz of `relay_core::NameProof`), for a page to hand to another chain's page |
| `registrations(first, last, before, after) { edges { node { chain channel by block { blockNum blockTime } } } }` | The registrations made here, from relay's history event `chainRegistered`: the chain, the channel, the account whose action registered it, and its block |
| `endorsements(...) { edges { node { chain channel block { blockNum blockTime } } } }` | The endorsements by this chain's producers, from the history event `channelEndorsed` |

A sending service's own query answers `relayBody(toChain, seq)`: see
[Sending](#sending).

## The carrier program

`carrier/`: `carry <sending chain's address> <receiving chain's address> --as <account> [--sign <key>] [--register] [--channel <hex>] [--void] [--from-seq <n>] [--once] [--every <s>] [--ca <pem>]`.

| | |
|---|---|
| `--register` | Registers the sending chain if the receiving chain has no channel for it, and proves what it calls itself in the same transaction. Where no name can be proven on the new channel yet, it registers unnamed and says so |
| Which channel | It prints, once for each service, the channel it proves that service's messages for and why: named with `--channel`, the one the service declared, or the one the receiving chain endorsed |
| What it posts | For each message not finished: the receiving SERVICE's `receive(channel, checkpoint, events, record, body)`, with the claims beside the transaction. Generic: it knows no service |
| The body | From `<fromService>.<sending host>/graphql`, `relayBody(toChain, seq)`. A body that does not have the record's hash is not used. No body: the message is left, and said |
| The channel | `--channel` if given; else the one the message's service has declared; else the one the receiving chain endorsed for the sending chain; none of them: the message is left, and said. A proof needs no declaration: a receiving service may call `relay.listen` in its own `receive` (rly-echo does, for the endorsed channel), so a first message is carried like any other |
| `--void` | Voids each message that has expired by the receiving chain's clock, and carries the notice home in the same run (the sending service's `receive` on the sending chain, as the same account). A notice's body is rebuilt from the voiding chain's `voided` list |
| An account on one chain only | It says so at start: a void and a receive are posted by `--as` on the receiving chain and a notice by `--as` on the sending chain; someone with an account there can do either for anybody |

## Testing a service that uses relay

A receiving service cannot accept a message without a proof. The crate
`relay-testing` (`packages/user/Relay/testing`) gives a test what a
carrier would fetch between two tester chains in one test process: after
a real `send`, the message's record with the real claims and proofs, to
post with your service's own `receive`, which calls `relay.accept`.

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
    // Your service on b declares it: an action of yours that calls relay.listen(a.id, a_on_b).
    my_service::Wrapper::push_from(&b.chain, ALICE).listen(a.id, a_on_b).get()?;
    // An action of yours that calls relay.send(b.id, ..., sha256(body), days), pushed as usual:
    let seq = my_service::Wrapper::push_from(&a.chain, ALICE).send_it(b.id, body.clone()).get()?;
    a.produce_to(a.checkpoint_after(a.head()));   // the message's checkpoint: every 4 blocks here
    let got = receivable(&a, &b, a_on_b, seq).unwrap();   // the record, the claims and their proofs
    b.post(&got.proofs, vec![my_service::Wrapper::pack_from(ALICE).receive(a_on_b, got.checkpoint, got.events, got.record, body)]).ok()?;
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
| `receivable(from, to, channel, seq) -> Option<Receivable>` | Message `seq`'s record, its events claim, the checkpoint claim if `to` does not hold it, and the proofs. None: not sent, or its checkpoint block is not produced: `from.produce_to(from.checkpoint_after(block))` |
| `b.post(&proofs, actions)`, `b.post_in_block(...)`, `b.post_raw(claims, proofs, actions)` | A transaction with the claims' digests and the proofs beside it; the same leaving the block open; and one with claims and proofs as given |
| `b.now()`, `b.at(time)` | The chain's block time, and moving it forward: what expiry and the void window are tested with. A posted transaction ends its block and the next is a second later |
| `a.messages(to, seqs)`, `a.checkpoint(number, held)`, `a.descent()` | The pieces, to alter a proof and see it refused (`test-service/echo/src/tests.rs`) |

A tester chain does not sign. The commits and block signatures a producer
makes are made by `relay-testing` with the producer's key, over the same
bytes, for the chain's real headers.

## Differences from relay.md

| | relay.md | Here | Why |
|---|---|---|---|
| `endorse`, `endorsed` | Deleted on the page, with lanes proposed | Still here, unchanged | Waits for the owner's decision. Nothing in accept, void or the records depends on endorsement: a message counts on the channel its service declared |
| `listen` | The record may come to name its channels | A service declares its channel; read through one function (`counts_on`) | The same decision |
| A void's notice never expires | On the page | A notice lives 22 days and `notify` sends it again; the void is kept for good on the voiding chain | A proof cannot outlive the 30 days the merkle service keeps it |
| `channel`, `chainId`, `listening` | Queries | Also actions | A service cannot read `relay`'s tables |
| A channel's row | Name, consensus, changes | And `endorsed`, `anyOneProducer`, `descentProven`, `verifiers` | The marks, and the verify services the producers' keys name |
| Verify services across a change of producers | Checked by the local service of the same name and code | A change after which the producers' keys use a service, or a version of one, the set before did not is refused | A claim does not carry the list. Open on the page (RL-O33) |
