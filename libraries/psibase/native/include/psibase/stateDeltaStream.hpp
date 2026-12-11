#pragma once

// The stream of state deltas (doc/consensus/state-deltas.md, "The
// stream"): what a joining node asks and the messages it is given. The
// twin of the forms and of `serve` in
// rust/node/psinode/src/delta_stream.rs. No socket is here: `serve` hands
// each message to its caller.
//
// | Who | Sends |
// |---|---|
// | The joiner, once | A text message `{"after": N, "id": "<hex>"}`: the
// |   last block whose state it has and that block's id (`{"after": 1}`
// |   with no state) |
// | The node | One binary message for each block after N, in order
// |   (frameDelta), up to the block below its head as it is when the
// |   stream gets there; then one frameEnd message. Or a frameError
// |   message, and nothing after it |
//
// The stream ends at the head; it does not follow.
//
// A joiner with no state may ask for a delta set first (`"set": true`,
// frameSet): the newest the node has, or with `"before": N` the newest
// whose checkpoint is below block N (a joiner that stops at a block the
// operator named needs a set from before it).
//
// A delta message, integers little-endian:
//
// | Bytes | Is |
// |---|---|
// | 1 | frameDelta |
// | 4 | The block's number |
// | 32, 8 | The id and the size of its delta, as the next block's header
// |   names them |
// | 4, then that many | The header of the next block (PSSZ BlockHeader,
// |   without authCode: the bytes its id is the hash of) |
// | The rest | The delta's canonical bytes |

#include <psibase/block.hpp>
#include <psibase/db.hpp>
#include <psibase/stateDelta.hpp>

#include <chrono>
#include <filesystem>
#include <functional>
#include <optional>
#include <string>
#include <string_view>

namespace psibase::state_delta
{
   // The first byte of the last message: the stream is at the node's
   // head. Then 4 bytes: the number of the last block whose delta was
   // sent (the joiner's own `after` if none was).
   inline constexpr unsigned char frameEnd = 0;
   // The first byte of a delta's message
   inline constexpr unsigned char frameDelta = 1;
   // The first byte of the message that ends a stream that failed; the
   // rest is the reason, as text
   inline constexpr unsigned char frameError = 2;
   // The first byte of the message that begins a stream from a delta set
   // (the joiner asked with `"set": true` and the node has a set). Then 4
   // bytes: the checkpoint; 32: the set id; 4 and that many: the set's
   // directory block; the rest: the state of the node's merge at that
   // checkpoint as text (Schedule::toText: the kinds of the set's deltas
   // and the merges that are decided, which the joiner needs to go on
   // merging). Unattested: the joiner takes the id on the node's word.
   inline constexpr unsigned char frameSet = 3;
   // The first byte of a message with a piece of a delta of the set.
   // Then 4 bytes: the entry's place in the set; 4: the chunk's place in
   // the delta's file; the rest: the chunk, 1 MiB or less (only an
   // entry's last is less). Entries in order, chunks in order.
   inline constexpr unsigned char frameChunk = 4;

   // Messages a reader's thread has read ahead of its connection, and
   // messages a reader's connection holds that are not written yet
   inline constexpr std::size_t streamQueue  = 4;
   inline constexpr std::size_t streamOutbox = 4;

   // One delta's message, taken apart. The spans lie in the message.
   struct DeltaFrame
   {
      std::uint32_t blockNum = 0;
      StateDeltaRef reference;
      // The header of the next block: its bytes as they came (exactly a
      // packed header, or the message is refused), what they say, and
      // the id that is the hash of those bytes (L2)
      std::span<const char> nextHeaderBytes;
      BlockHeader           nextHeader;
      Checksum256           nextId;
      View                  delta;
   };
   // The message of the delta of block `blockNum`. `nextHeader`: the
   // packed header of the next block, as this node's block log has it
   // (with authCode or without). Fault: it names no state delta.
   Bytes deltaFrame(std::uint32_t blockNum, std::span<const char> nextHeader, View delta);
   // A frameDelta message (its first byte is not looked at). Fault: cut
   // short, or its header is not exactly a packed header.
   DeltaFrame readDeltaFrame(View frame);

   // What a joiner asks for: its one text message
   struct Request
   {
      // The last block whose state the joiner has; 1 with no state
      std::uint32_t after = 1;
      // That block's id
      std::optional<Checksum256> id;
      // A delta set first, if the node has one. Only with no state.
      bool set = false;
      // With `set`: the newest set whose checkpoint is below this block,
      // not the newest of all
      std::optional<std::uint32_t> before;
      friend bool                  operator==(const Request&, const Request&) = default;

      // Fault: not such a message
      static Request fromText(std::string_view text);
      std::string    toText() const;
   };

   // Every message of the stream a joiner that sent `request` is given,
   // in order, each handed to `put` (false: the joiner is gone). `shared`:
   // a handle of the calling thread on the node's database. `deltas`:
   // where the node keeps its block deltas. `headWait`: how long the
   // delta of a set's last block is waited for when that block is the
   // node's head; `alive`, if given, is asked ten times a second while
   // that wait lasts, and false ends the stream (the joiner is gone, or
   // the node is stopping). What the stream gives is not removed while it
   // gives it (stateDeltaPrune.hpp: a lease).
   using Put = std::function<bool(Bytes)>;
   void serve(SharedDatabase&              shared,
              const std::filesystem::path& deltas,
              const Request&               request,
              const Put&                   put,
              std::chrono::milliseconds    headWait,
              const std::function<bool()>& alive = {});

   // What the node answers GET <admin>/state-delta/<rest> with, by block
   // number on this node's chain (state-deltas.md, "The stream"): `<N>`
   // the canonical bytes of the delta of block N; `<N>/next-header` the
   // header of block N + 1, which names it (PSSZ, without authCode: the
   // bytes of the block log's row, cut, not packed again); `<N>/block`
   // block N as PSSZ. Nothing (404): no such block, no block after it,
   // or no delta. The twin of serve_state_delta in
   // rust/node/psinode/src/http.rs.
   std::optional<std::vector<char>> adminRead(SharedDatabase&              shared,
                                              const std::filesystem::path& deltas,
                                              std::string_view             rest);

   // Delta messages read from the files for all readers so far
   std::uint64_t streamMessagesRead();
}  // namespace psibase::state_delta
