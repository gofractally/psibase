#include <psibase/stateDeltaStream.hpp>

#include <psibase/blockStore.hpp>
#include <psibase/exactPssz.hpp>
#include <psibase/stateDeltaMerger.hpp>
#include <psibase/stateDeltaPrune.hpp>

#include <psio/to_hex.hpp>
#include <rapidjson/document.h>

#include <atomic>
#include <charconv>
#include <cstring>
#include <fstream>
#include <iterator>
#include <limits>
#include <thread>

namespace psibase::state_delta
{
   namespace
   {
      std::atomic<std::uint64_t> messagesRead{0};

      void put32(Bytes& out, std::uint32_t value)
      {
         for (int i = 0; i < 4; ++i)
            out.push_back(static_cast<unsigned char>(value >> (8 * i)));
      }
      void put64(Bytes& out, std::uint64_t value)
      {
         for (int i = 0; i < 8; ++i)
            out.push_back(static_cast<unsigned char>(value >> (8 * i)));
      }
      std::uint32_t get32(View in, std::size_t at)
      {
         std::uint32_t value = 0;
         for (int i = 0; i < 4; ++i)
            value |= static_cast<std::uint32_t>(in[at + i]) << (8 * i);
         return value;
      }
      std::uint64_t get64(View in, std::size_t at)
      {
         std::uint64_t value = 0;
         for (int i = 0; i < 8; ++i)
            value |= static_cast<std::uint64_t>(in[at + i]) << (8 * i);
         return value;
      }
      void append(Bytes& out, std::span<const char> bytes)
      {
         out.insert(out.end(), bytes.begin(), bytes.end());
      }
      void append(Bytes& out, std::string_view text)
      {
         out.insert(out.end(), text.begin(), text.end());
      }

      int nibble(char ch)
      {
         if (ch >= '0' && ch <= '9')
            return ch - '0';
         if (ch >= 'a' && ch <= 'f')
            return ch - 'a' + 10;
         if (ch >= 'A' && ch <= 'F')
            return ch - 'A' + 10;
         return -1;
      }

      // The canonical bytes of the delta of block `id`, from its file.
      // Nothing: this node has no such file.
      std::optional<Bytes> readStored(const std::filesystem::path& deltas, const Checksum256& id)
      {
         const auto      path = blockDeltaFile(deltas, id);
         std::error_code ec;
         if (!std::filesystem::exists(path, ec))
            return std::nullopt;
         std::ifstream in{path, std::ios::binary};
         if (!in)
            throw Fault("state delta of block " + psio::to_hex(id.begin(), id.end()) +
                        ": cannot be read");
         Bytes bytes{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
         if (in.bad())
            throw Fault("state delta of block " + psio::to_hex(id.begin(), id.end()) +
                        ": cannot be read");
         return bytes;
      }

      struct Gone
      {
      };

      // The set of the node's last finished checkpoint, from the merge
      // thread's files (they are whole when they are named, and nothing
      // here waits for that thread). Nothing: the node has no set yet.
      // Gone: the reader is gone. Fault: what the joiner is told.
      //
      // `before`: the newest set whose checkpoint is below that block,
      // from the schedules kept beside the sets (keepSchedule); a set an
      // attested one has replaced is there for its grace time, and for as
      // long as a stream holds it: the stream holds the set it has chosen
      // and then looks whether it is still there (a removal takes the
      // schedule first), and chooses again if not. With the checkpoint,
      // what holds the set: the caller lets go of it when it holds the
      // blocks' deltas from the checkpoint on.
      std::optional<std::pair<std::uint32_t, prune::LeaseGuard>> sendSet(
          const std::filesystem::path& deltas,
          std::optional<std::uint32_t> before,
          const Put&                   put)
      {
         const auto              sets  = setsDirectory(deltas);
         int                     tries = 0;
         std::optional<Schedule> schedule;
         std::uint32_t           checkpoint = 0;
         std::optional<prune::LeaseGuard> held;
         for (;;)
         {
            if (before)
            {
               schedule = scheduleBefore(sets, *before);
               if (!schedule)
               {
                  // (a node that has made no set yet gives the blocks'
                  // deltas alone)
                  if (!scheduleBefore(sets, std::numeric_limits<std::uint32_t>::max()))
                     return std::nullopt;
                  // Whether this node removed sets (since it started:
                  // the pruner's count), or never had one that old.
                  const auto kept = prune::keptSchedules(sets);
                  if (prune::heldOf(deltas).removedFiles == 0 && !kept.empty())
                     throw Fault("this node has no delta set below block " +
                                 std::to_string(*before) + ": its oldest is the one at block " +
                                 std::to_string(kept.begin()->first) +
                                 ", and it has removed none since it started. There is no "
                                 "older set to join from here");
                  throw Fault("this node's delta sets below block " + std::to_string(*before) +
                              " have been removed: a newer set is attested and has replaced them");
               }
            }
            else
            {
               std::ifstream in{stateFile(deltas), std::ios::binary};
               if (!in)
                  return std::nullopt;
               std::string text{std::istreambuf_iterator<char>{in},
                                std::istreambuf_iterator<char>{}};
               if (in.bad())
                  return std::nullopt;
               // (the lines about merges that are done before their place
               // are the node's own)
               schedule = Schedule::fromText(text, [](auto) { return true; });
            }
            if (!schedule->checkpoint)
               return std::nullopt;
            checkpoint = *schedule->checkpoint;
            held.emplace(prune::lease(deltas, prune::Lease{checkpoint, checkpoint}));
            std::error_code ec;
            if (std::filesystem::exists(scheduleFile(sets, checkpoint), ec))
               break;
            if (++tries == 8)
               throw Fault("the delta set at block " + std::to_string(checkpoint) +
                           " has been removed");
         }
         const auto block = setDirectory(schedule->entries);
         const auto id    = sha256(block.data(), block.size());
         const auto text  = schedule->toText();
         Bytes      frame;
         frame.reserve(41 + block.size() + text.size());
         // assign, not push_back: GCC 15 warns there (-Wfree-nonheap-object)
         frame.assign(1, frameSet);
         put32(frame, checkpoint);
         frame.insert(frame.end(), id.begin(), id.end());
         put32(frame, static_cast<std::uint32_t>(block.size()));
         frame.insert(frame.end(), block.begin(), block.end());
         append(frame, std::string_view{text});
         if (!put(std::move(frame)))
            throw Gone{};
         const auto merged = mergedDirectory(deltas);
         for (std::size_t index = 0; index < schedule->entries.size(); ++index)
         {
            const auto& entry = schedule->entries[index];
            auto        fault = [&](const char* why)
            {
               return Fault("the delta of blocks " + std::to_string(entry.first) + " to " +
                            std::to_string(entry.last) + ": " + why);
            };
            std::ifstream file{fileOf(merged, entry.file.ref.id), std::ios::binary};
            if (!file)
               throw fault("cannot be read");
            std::uint64_t left  = entry.file.ref.size;
            std::uint32_t chunk = 0;
            for (;;)
            {
               const auto take =
                   static_cast<std::size_t>(std::min<std::uint64_t>(left, site_files::chunkSize));
               Bytes piece;
               piece.reserve(9 + take);
               piece.push_back(frameChunk);
               put32(piece, static_cast<std::uint32_t>(index));
               put32(piece, chunk);
               piece.resize(9 + take);
               file.read(reinterpret_cast<char*>(piece.data() + 9),
                         static_cast<std::streamsize>(take));
               if (static_cast<std::size_t>(file.gcount()) != take)
                  throw fault("failed to fill whole buffer");
               if (!put(std::move(piece)))
                  throw Gone{};
               left -= take;
               ++chunk;
               if (left == 0)
                  break;
            }
         }
         return std::pair{checkpoint, std::move(*held)};
      }
   }  // namespace

   Bytes deltaFrame(std::uint32_t blockNum, std::span<const char> nextHeader, View delta)
   {
      // (the bytes the next block's id is the hash of: header-v2.md, L1;
      // cut from the bytes given, nothing is packed again)
      std::vector<char> storage;
      const auto        header = headerWithoutAuthCode(nextHeader, storage);
      const auto        read   = exactPssz<BlockHeader>(header);
      const auto&       named  = read.previousDelta;
      if (!named)
         throw Fault("the header of block " + std::to_string(read.blockNum) +
                     " names no state delta");
      Bytes frame;
      frame.reserve(49 + header.size() + delta.size());
      // assign, not push_back: GCC 15 warns there (-Wfree-nonheap-object)
      frame.assign(1, frameDelta);
      put32(frame, blockNum);
      frame.insert(frame.end(), named->id.begin(), named->id.end());
      put64(frame, named->size);
      put32(frame, static_cast<std::uint32_t>(header.size()));
      append(frame, header);
      frame.insert(frame.end(), delta.begin(), delta.end());
      return frame;
   }

   DeltaFrame readDeltaFrame(View frame)
   {
      if (frame.size() < 49)
         throw Fault("a state delta message that is cut short");
      DeltaFrame out;
      out.blockNum = get32(frame, 1);
      std::memcpy(out.reference.id.data(), frame.data() + 5, 32);
      out.reference.size   = get64(frame, 37);
      const auto headerLen = static_cast<std::size_t>(get32(frame, 45));
      const auto rest      = frame.subspan(49);
      if (rest.size() < headerLen)
         throw Fault("a state delta message that is cut short");
      out.nextHeaderBytes = {reinterpret_cast<const char*>(rest.data()), headerLen};
      try
      {
         out.nextHeader = exactPssz<BlockHeader>(out.nextHeaderBytes);
         out.nextId     = packedHeaderBlockId(out.nextHeaderBytes);
      }
      catch (std::exception& e)
      {
         throw Fault("the header of block " + std::to_string(out.blockNum + 1) + ": " + e.what());
      }
      out.delta = rest.subspan(headerLen);
      return out;
   }

   Request Request::fromText(std::string_view text)
   {
      rapidjson::Document json;
      json.Parse(text.data(), text.size());
      if (json.HasParseError())
         throw Fault("not JSON");
      auto find = [&](const char* name) -> const rapidjson::Value*
      {
         if (!json.IsObject())
            return nullptr;
         auto found = json.FindMember(name);
         return found == json.MemberEnd() ? nullptr : &found->value;
      };
      auto number = [&](const char* name) -> std::optional<std::uint32_t>
      {
         const auto* value = find(name);
         if (!value)
            return std::nullopt;
         if (!value->IsUint())
            throw Fault(std::string(name) + ": not a block number");
         return value->GetUint();
      };
      Request    request;
      const auto after = number("after");
      if (!after)
         throw Fault("after: not a block number");
      request.after = *after;
      if (const auto* id = find("id"))
      {
         bool good = id->IsString() && id->GetStringLength() == 64;
         if (good)
         {
            const char* digits = id->GetString();
            request.id.emplace();
            for (std::size_t i = 0; i < 32 && good; ++i)
            {
               const int high = nibble(digits[2 * i]), low = nibble(digits[2 * i + 1]);
               good = high >= 0 && low >= 0;
               (*request.id)[i] = static_cast<Checksum256::value_type>((high & 15) * 16 + (low & 15));
            }
         }
         if (!good)
            throw Fault("id: not a block id");
      }
      if (const auto* set = find("set"))
         request.set = set->IsBool() && set->GetBool();
      if (request.set && request.after != 1)
         throw Fault("set: only a joiner with no state is given a set");
      request.before = number("before");
      if (request.before && !request.set)
         throw Fault("before: only with set");
      return request;
   }

   std::string Request::toText() const
   {
      std::string text = "{\"after\":" + std::to_string(after);
      if (id)
         text += ",\"id\":\"" + psio::to_hex(id->begin(), id->end()) + "\"";
      if (set)
         text += ",\"set\":true";
      if (before)
         text += ",\"before\":" + std::to_string(*before);
      return text + "}";
   }

   std::uint64_t streamMessagesRead()
   {
      return messagesRead.load(std::memory_order_relaxed);
   }

   std::optional<std::vector<char>> adminRead(SharedDatabase&              shared,
                                              const std::filesystem::path& deltas,
                                              std::string_view             rest)
   {
      bool header = false, block = false;
      if (rest.ends_with("/next-header"))
      {
         header = true;
         rest.remove_suffix(12);
      }
      if (rest.ends_with("/block"))
      {
         block = true;
         rest.remove_suffix(6);
      }
      // (a number as the Rust node reads one: digits, a `+` before them
      // allowed, nothing else)
      if (rest.size() > 1 && rest.front() == '+')
         rest.remove_prefix(1);
      std::uint32_t number = 0;
      {
         const auto [end, ec] = std::from_chars(rest.data(), rest.data() + rest.size(), number);
         if (rest.empty() || ec != std::errc{} || end != rest.data() + rest.size())
            return std::nullopt;
      }
      Database database{shared, shared.getHead()};
      auto     reading = database.startRead();
      if (block)
      {
         auto found = database.getBlock(number);
         if (!found)
            return std::nullopt;
         return psio::to_pssz(*found);
      }
      if (number == std::numeric_limits<std::uint32_t>::max())
         return std::nullopt;
      const auto row = database.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, number + 1));
      if (!row)
         return std::nullopt;
      if (header)
      {
         // (the bytes the next block's id is the hash of: header-v2.md, L1)
         std::vector<char> storage;
         const auto        bytes = headerWithoutAuthCode(storedHeaderBytes(*row), storage);
         return std::vector<char>(bytes.begin(), bytes.end());
      }
      // (the id of block N is what the next header builds on)
      const auto previous = storedHeader(*row).previous;
      try
      {
         const auto delta = readStored(deltas, previous);
         if (!delta)
            return std::nullopt;
         return std::vector<char>(delta->begin(), delta->end());
      }
      catch (Fault&)
      {
         return std::nullopt;
      }
   }

   void serve(SharedDatabase&              shared,
              const std::filesystem::path& deltas,
              const Request&               request,
              const Put&                   put,
              std::chrono::milliseconds    headWait,
              const std::function<bool()>& alive)
   {
      auto fail = [&](std::string_view reason)
      {
         Bytes frame{frameError};
         append(frame, reason);
         put(std::move(frame));
      };
      const auto after = request.after;
      if (after == std::numeric_limits<std::uint32_t>::max() || after + 1 < firstBlock)
         return fail("after: not a block number");
      std::uint32_t number = after + 1;
      // What this stream gives is not removed while it gives it
      // (stateDeltaPrune.hpp): the blocks' deltas from here on, and the
      // set, which sendSet holds for itself.
      auto held  = prune::lease(deltas, prune::Lease{std::nullopt, number});
      bool first = true;
      // The set first, if it is asked for and there is one: its block,
      // then every delta it names, a chunk a message, read from the
      // files. The stream of block deltas then begins at the checkpoint's
      // own (which the joiner keeps and does not apply).
      // The delta of the set's last block must follow the set: the joiner
      // has to name it when it runs the next block. If that block is the
      // node's head, no header names its delta yet: the stream waits for
      // the next block (`headWait` at most).
      std::optional<std::uint32_t> keep;
      std::int64_t                 waited = 0;
      try
      {
         if (request.set)
         {
            if (auto sent = sendSet(deltas, request.before, put))
            {
               number = sent->first;
               first  = false;
               keep   = sent->first;
               held.movedTo(prune::Lease{std::nullopt, sent->first});
               // (what held the set goes here)
            }
         }
         for (;;)
         {
            // A run of blocks with one read of the head: the blocks made
            // since the run before are seen.
            std::size_t sent = 0;
            {
               Database reading{shared, shared.getHead()};
               auto     session = reading.startRead();
               // (rows of the block log are stored blocks: the header is
               // read from the row, nothing inflated)
               auto rowOf = [&](std::uint32_t n)
               { return reading.kvGetRaw(DbId::blockLog, psio::encode(psio::key{}, n)); };
               while (sent < 256)
               {
                  if (first)
                  {
                     first = false;
                     if (after >= 2)
                     {
                        if (auto row = rowOf(number))
                        {
                           if (!request.id)
                              return fail("id: the joiner's block has none");
                           if (storedHeader(*row).previous != *request.id)
                              return fail("block " + std::to_string(after) +
                                          " of this node's chain is not the block the joiner is at");
                        }
                     }
                  }
                  if (number == std::numeric_limits<std::uint32_t>::max())
                     break;
                  const auto row = rowOf(number + 1);
                  if (!row)
                     break;
                  // (the row is this read's until the next: copied)
                  const auto        bytes = storedHeaderBytes(*row);
                  std::vector<char> next(bytes.begin(), bytes.end());
                  // (the id of the block is what the next header builds on)
                  const auto previous = storedHeader(*row).previous;
                  const auto delta    = readStored(deltas, previous);
                  if (!delta)
                     return fail("this node does not have the state delta of block " +
                                 std::to_string(number));
                  auto frame = deltaFrame(number, next, *delta);
                  messagesRead.fetch_add(1, std::memory_order_relaxed);
                  if (!put(std::move(frame)))
                     return;
                  ++number;
                  ++sent;
               }
            }
            if (sent == 0 && keep == std::optional{number} && waited < headWait.count() / 100)
            {
               if (alive && !alive())
                  return;
               ++waited;
               std::this_thread::sleep_for(std::chrono::milliseconds(100));
               continue;
            }
            if (sent == 0)
            {
               Bytes frame{frameEnd};
               put32(frame, number - 1);
               put(std::move(frame));
               return;
            }
         }
      }
      catch (Gone&)
      {
      }
      catch (std::exception& e)
      {
         fail(e.what());
      }
   }
}  // namespace psibase::state_delta
