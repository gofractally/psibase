# The merkle service's interface

gofractally/psibase#2447. What a caller needs. Why: [`DESIGN.md`](DESIGN.md).
The bytes: [`RECEIPT-FORMAT.md`](RECEIPT-FORMAT.md).

## For the C++ emitter (`MerkleEventProxy`, `Actor.hpp`)

1. **On the wire:** service `merkle`, method `emit`.
2. **Arguments,** in this order:

   | | C++ type | |
   |---|---|---|
   | `thread` | `std::uint8_t` | the partition; there is one: `0` |
   | `key` | `std::vector<char>` | the sender's name for the event, at most 32 bytes |
   | `value` | `std::vector<char>` | the event's packed bytes |
   | `days` | `std::uint16_t` | how long the proof is kept, 1 to 30 |

   Returns `std::uint32_t`: the leaf's place in the block's tree, from 0.
   Provisional (events.md PB-E-O34): not a lasting name for the event, and
   not the chain-wide number `events.event` returned.
3. **The key the proxy passes** for an event a service declares in its
   `Events::Merkle`: the event's `MethodNumber`, 8 bytes, little-endian (its
   packed bytes). `thread` 0, `value` the packed arguments as before, `days`
   1. So: `psio::packed(std::tuple{std::uint8_t{0}, keyBytes, packedArgs, std::uint16_t{1}})`,
   called as the emitting service (the leaf's emitter is `getSender()` as
   `merkle` sees it). Proposed, not decided (PB-E-O33). **The consequence:**
   every event of that name from that service is listed, with its value and
   proof, to anyone who asks `merkle+1`. The generated emitter therefore
   suits only events meant for everyone. A service whose event is for its
   parties, or that names its events itself, calls `merkle.emit` with its
   own key. The Rust service macro's emitter does exactly the same.
4. **The leaf's bytes.** `Leaf { AccountNumber emitter; std::vector<char> key; std::vector<char> value; }`,
   reflected in that order; `leaf hash = sha256(00 || pssz(Leaf))`, which is
   `psibase::Merkle::hash_leaf(leaf)`. Worked example: emitter `tokens`,
   key the six bytes `proven`, value `01 02 03`:

   ```
   pssz(Leaf) = 10000000                 fixed part is 16 bytes
                00342d8afa07a40d         emitter (tokens), u64 little-endian
                10000000                 where key starts, from the end of the first word
                16000000                 where value starts
                70726f76656e             key
                010203                   value
   leaf hash  = 85a6f444544431c29ea225a29e1f4534d8a9087d5cfd352a382301c2a32eeebd
   ```

   (`merkle-core`'s test `the_worked_example` pins both.)

```cpp
struct Merkle
{
   static constexpr auto service = psibase::AccountNumber{"merkle"};
   std::uint32_t emit(std::uint8_t thread, std::vector<char> key, std::vector<char> value, std::uint16_t days);
};
PSIO_REFLECT(Merkle, method(emit, thread, key, value, days))
```

`events.event` refuses `EventDb::merkleEvent` ("a merkle event is emitted
with merkle.emit"). `events.merkleLeaf(leaf) -> u32` is for `merkle` only.

## What `emit` does

- Refuses a thread other than 0, a key over 32 bytes, days outside 1 to 30.
- First drops up to two events whose expiry has passed, earliest first.
- Appends the leaf's hash to the block's tree; keeps the event under
  (emitter, key, block number, place) with its expiry: this block's time
  plus `days`.
- A merkle event is public: anyone is given its value and its proof, with
  no session.

## `merkle+1` (queries; anyone, with no session, on a gated node too)

| | |
|---|---|
| `block(number) { number count root leaves { emitter hash } }` | a block's merkle events: how many, their root, each leaf's emitter and hash |
| `blockEvents(block) { event emitter key value hash expires }` | a block's merkle events in full, in order (key, value, hash in hex): for an explorer |
| `proof(emitter, key)` | the receipt (JSON text) of the latest event under the key; `key` is hex |
| `proofAt(emitter, key, block, event)` | the same for one exact event. Today a proof is made only for an event of the newest block (the query service cannot read an older block's header yet: DESIGN.md, development state) |
| `events(emitter, key) { block event }` | what is kept under a key, oldest first (the last 100) |
