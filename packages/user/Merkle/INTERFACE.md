# The merkle service's interface

gofractally/psibase#2447. What a caller needs; the reasons are in
[`DESIGN.md`](DESIGN.md), the bytes of a receipt in
[`RECEIPT-FORMAT.md`](RECEIPT-FORMAT.md).

## For the C++ emitter (`MerkleEventProxy`, `Actor.hpp`)

1. **Account and method, on the wire:** service `merkle`
   (`AccountNumber{"merkle"}`), method `emit` (`MethodNumber{"emit"}`).
2. **Arguments,** packed as the action's argument record, in this order:

   | | C++ type | |
   |---|---|---|
   | `type` | `psibase::MethodNumber` | the event's name, as a number (what `events.event` took as `type`) |
   | `data` | `std::vector<char>` | the event's packed arguments (what `events.event` took as `rawData`) |
   | `parties` | `std::vector<psibase::AccountNumber>` | the accounts that may fetch the receipt; at most 16 |

   So `psio::packed(std::tuple{methodNumber, packedArgs, std::vector<AccountNumber>{}})`:
   the old call without its first member (`EventDb::merkleEvent`) and with
   `parties` added at the end.
3. **Returns** `std::uint64_t` (`psibase::EventNumber`): the event's number,
   as `events.event` did. The chain's merkle events are counted from 1.
4. **Parties from the C++ proxy: none** (an empty vector). The proxy does
   not know who an event concerns. An event emitted with no parties is under
   the header's root and provable like any other; only nobody can fetch its
   receipt from a node's query. A C++ service that wants its users to get
   receipts calls `merkle.emit` itself with the accounts, as Tokens does.
   (The Rust emitter the service macro generates gives the readers of the
   event's first argument when that is an `Audience`, the convention history
   events have, and none otherwise.)

As a C++ declaration:

```cpp
struct Merkle
{
   static constexpr auto service = psibase::AccountNumber{"merkle"};
   void          init();
   std::uint64_t emit(psibase::MethodNumber               type,
                      std::vector<char>                   data,
                      std::vector<psibase::AccountNumber> parties);
};
PSIO_REFLECT(Merkle, method(init), method(emit, type, data, parties))
```

The leaf's emitter is `getSender()` as `merkle` sees it: the proxy must make
the call as the emitting service, as it does today.

`events.event` refuses `EventDb::merkleEvent` ("a merkle event is emitted
with merkle.emit"). `events.merkleLeaf(leaf) -> u32` is for `merkle` only.

## `merkle` (actions)

| | |
|---|---|
| `init()` | makes the row that numbers events; run at install |
| `emit(type, data, parties) -> u64` | above |

## `r-merkle` (queries)

GraphQL on `merkle`'s host:

| | Who | |
|---|---|---|
| `block(number) { number count root }` | anyone | how many merkle events the block has, and their root |
| `receipt(id)` | the signed-in account, if a party | the receipt's JSON text |
| `myReceipts(before, limit) { id block service type }` | the signed-in account | its own receipts, newest first |

Actions, for the emitting service's own query service (the sender must be
`service` or its registered query service):

| | |
|---|---|
| `receiptFor(service, id, account) -> string?` | the receipt of `service`'s event `id` for `account`, a party |
| `receiptsOf(service, account, before, limit) -> [ReceiptRef]` | `account`'s receipts of `service`'s events, newest first |
