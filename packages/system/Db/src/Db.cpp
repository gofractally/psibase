#include <services/system/Db.hpp>

#include <psibase/dispatch.hpp>

#include <array>
#include <limits>
#include <services/system/Transact.hpp>
#include <services/system/BlockLogRow.hpp>

using namespace psibase;
using namespace SystemService;

namespace
{
   bool isRead(KvMode mode)
   {
      return mode == KvMode::read || mode == KvMode::readWrite;
   }
   bool isWrite(KvMode mode)
   {
      return mode == KvMode::write || mode == KvMode::readWrite;
   }

   bool isPrivileged(AccountNumber sender)
   {
      auto row = Native::tablesDirect(KvMode::read).open<CodeTable>().get(sender);
      return row && (row->flags & CodeRow::isPrivileged);
   }
   void dbError(AccountNumber sender, DbId db, std::string_view verb)
   {
      std::string message = sender.str() + " cannot ";
      message += verb;
      message += " db ";
      message += to_string(db);
      abortMessage(message);
   }
   void prefixError(AccountNumber sender, std::span<const char> prefix, std::string_view verb)
   {
      std::string message = sender.str() + " cannot ";
      message += verb;
      message += " another service's prefix";
      if (prefix.size() >= sizeof(std::uint64_t))
      {
         std::uint64_t value;
         auto          endService = prefix.begin() + sizeof(std::uint64_t);
         std::reverse_copy(prefix.begin(), endService, reinterpret_cast<char*>(&value));
         message += ": ";
         message += AccountNumber{value}.str();
         if (prefix.end() - endService >= sizeof(std::uint16_t))
         {
            auto          endTable = endService + sizeof(std::uint16_t);
            std::uint16_t table;
            std::reverse_copy(endService, endTable, reinterpret_cast<char*>(&table));
            message += ':';
            message += std::to_string(table);
         }
      }
      abortMessage(message);
   }
}  // namespace

namespace
{
   // What proves this chain's blocks to another chain: a block's signature
   // (blockProof) and the node's records (blockConfirm, producerChange,
   // firstBlock).
   // THE EVENTS DATABASES of index threads 1 to 3: database 16 + thread
   // (gofractally/psibase#2405). Each is written by the index services of
   // its thread and by nothing else; an index service opens its own as its
   // ordinary `service` database, which the node maps for it.
   bool isEvents(DbId db)
   {
      auto number = static_cast<std::uint32_t>(db);
      return number >= 17 && number <= 19;
   }

   bool provesBlocks(DbId db)
   {
      return db == DbId::blockProof || psibase::isNodeRecord(db);
   }
}  // namespace

UniqueKvHandle Db::open(DbId db, psio::pssz_view<std::vector<char>> prefixView, KvMode mode)
{
   auto prefix = std::span<const char>(prefixView);
   auto sender = getSender();
   if (db == DbId::service || db == DbId::writeOnly)
   {
      if (isWrite(mode))
      {
         auto expected = psio::to_key(sender);
         if (!std::ranges::starts_with(prefix, expected))
         {
            prefixError(sender, prefix, "write to");
         }
      }
      else
      {
         auto expected = psio::encode(psio::key{}, sender);
         // Subaccounts of the same primary account, all have
         // shared read access
         expected.pop_back();
         if (!std::ranges::starts_with(prefix, expected))
         {
            prefixError(sender, prefix, "read from");
         }
      }
   }
   else if (isEvents(db))
   {
      // READ ONLY, for anybody, under the rule of the `service` database:
      // a service reads the rows of the accounts that share the first
      // seven bytes of its own, so a query service (`merkle+1`) reads
      // what its index service (`merkle`) wrote, and nobody else's.
      // Nothing is written here through `db`: privileged or not.
      if (isWrite(mode))
      {
         dbError(sender, db, "write");
      }
      auto expected = psio::encode(psio::key{}, sender);
      expected.pop_back();
      if (!std::ranges::starts_with(prefix, expected))
      {
         prefixError(sender, prefix, "read from");
      }
   }
   else if (db == DbId::native)
   {
      if (isWrite(mode) && !isPrivileged(sender))
      {
         dbError(sender, db, "write");
      }
   }
   else if (db == DbId::blockLog)
   {
      // Rows of the block log hold other accounts' transactions. No
      // service is given them: headers are read with blockHeader and
      // blockHeaders (gofractally/psibase#2446).
      if (isPrivileged(sender))
      {
         if (isWrite(mode))
         {
            dbError(sender, db, "write");
         }
      }
      else
      {
         dbError(sender, db, "open");
      }
   }
   else if (provesBlocks(db))
   {
      // THE NODE'S RECORDS FOR A LIGHT CLIENT (gofractally/psibase#2448):
      // a block's signature, the producers' commits for a block, each
      // change of the producers with what proves it, and the first
      // block's header. They are public as a header is: they are what
      // proves this chain's blocks to another chain. `merkle+1`, the
      // merkle service's query service, a trusted system utility, puts
      // them in the proofs a carrier fetches. Read only; the node refuses
      // them outside a query.
      if (sender == AccountNumber{"merkle+1"} || isPrivileged(sender))
      {
         if (isWrite(mode))
         {
            dbError(sender, db, "write");
         }
      }
      else
      {
         dbError(sender, db, "open");
      }
   }
   else
   {
      dbError(sender, db, "open");
   }

   return UniqueKvHandle{psibase::kvOpen(db, prefix, mode)};
}

// THE HEADER READS
//
// A row of the block log is megabytes for a large block, and this service
// has the allocator that never gives memory back. So a row is never taken
// into memory: the node is asked for it (kvGet answers with its size and
// keeps it), and then only the bytes wanted are copied out of it
// (getResult with an offset): the few that say where the header is, and the
// header.
namespace
{
   constexpr std::uint32_t missing = 0xffff'ffffu;

   std::array<char, 4> blockKey(BlockNum blockNum)
   {
      return {static_cast<char>(blockNum >> 24), static_cast<char>(blockNum >> 16),
              static_cast<char>(blockNum >> 8), static_cast<char>(blockNum)};
   }

   BlockNum blockNumOfKey(std::span<const char> key)
   {
      check(key.size() == 4, "not a key of the block log");
      BlockNum result = 0;
      for (char c : key)
         result = (result << 8) | static_cast<std::uint8_t>(c);
      return result;
   }

   struct BlockLogReader
   {
      UniqueKvHandle handle{psibase::kvOpen(DbId::blockLog, {}, KvMode::read)};

      // Asks the node for the row of `blockNum`: its size, or `missing`.
      // The row stays with the node.
      std::uint32_t seek(BlockNum blockNum) const
      {
         auto key = blockKey(blockNum);
         return raw::kvGet(handle, key.data(), key.size());
      }

      // Where the header is in the row last asked for
      RowSlice headerSlice(std::uint32_t rowSize) const
      {
         std::array<char, blockLogHeaderPrefix> prefix;
         auto have  = std::min<std::uint32_t>(rowSize, prefix.size());
         raw::getResult(prefix.data(), have, 0);
         auto slice = blockLogHeaderSlice(std::span<const char>{prefix.data(), have}, rowSize);
         check(slice.has_value(), "block log row is not a block");
         return *slice;
      }

      // The header of `blockNum` and the size of its row, without its id
      std::optional<BlockHeaderRead> read(BlockNum blockNum) const
      {
         auto size = seek(blockNum);
         if (size == missing)
            return std::nullopt;
         auto            slice = headerSlice(size);
         BlockHeaderRead result;
         result.size = size;
         result.header.resize(slice.size);
         raw::getResult(result.header.data(), slice.size, slice.offset);
         return result;
      }

      // The id of `blockNum`, which the log holds. A block's id is a hash
      // of its header (BlockInfo). It is not worked out here: the block
      // after names it (`previous`), and for the newest block the status
      // row has it.
      Checksum256 idOf(BlockNum blockNum, const BlockHeaderRead& block) const
      {
         auto size = seek(blockNum + 1);
         if (size != missing)
         {
            auto                                      slice = headerSlice(size);
            std::array<char, packedHeaderPreviousEnd> start;
            check(slice.size >= start.size(), "block log row is not a block");
            raw::getResult(start.data(), start.size(), slice.offset);
            return packedHeaderPrevious(start);
         }
         auto status = Native::tablesDirect(KvMode::read).open<StatusTable>().get({});
         if (status && status->head && status->head->header.blockNum == blockNum)
            return status->head->blockId;
         return BlockInfo{psio::from_pssz<BlockHeader>(psio::trusted{block.header})}.blockId;
      }
   };
}  // namespace

std::optional<BlockHeaderRead> Db::blockHeader(BlockNum blockNum)
{
   BlockLogReader log;
   auto           result = log.read(blockNum);
   if (result)
      result->id = log.idOf(blockNum, *result);
   return result;
}

std::vector<BlockHeaderRead> Db::blockHeaders(BlockNum first, std::uint32_t count)
{
   std::vector<BlockHeaderRead> result;
   BlockLogReader               log;
   count               = std::min(count, maxBlockHeaders);
   std::uint64_t bytes = 0;
   for (BlockNum blockNum = first; result.size() < count; ++blockNum)
   {
      auto size = log.seek(blockNum);
      if (size == missing)
         break;
      auto slice = log.headerSlice(size);
      if (!result.empty() && bytes + slice.size > maxBlockHeaderBytes)
         break;
      BlockHeaderRead read;
      read.size = size;
      read.header.resize(slice.size);
      raw::getResult(read.header.data(), slice.size, slice.offset);
      bytes += slice.size;
      // Each block names the one before it
      if (!result.empty())
         result.back().id = packedHeaderPrevious(read.header);
      result.push_back(std::move(read));
      if (blockNum == std::numeric_limits<BlockNum>::max())
         break;
   }
   if (!result.empty())
   {
      auto last        = first + static_cast<BlockNum>(result.size() - 1);
      result.back().id = log.idOf(last, result.back());
   }
   return result;
}

std::optional<BlockLogRange> Db::blockRange()
{
   UniqueKvHandle           handle{psibase::kvOpen(DbId::blockLog, {}, KvMode::read)};
   TableIndex<Block, std::uint32_t> index{static_cast<KvHandle>(handle), {}, false};
   auto                     first = index.begin();
   if (first == index.end())
      return std::nullopt;
   auto last = index.end();
   --last;
   return BlockLogRange{blockNumOfKey(first.keyWithoutPrefix()),
                        blockNumOfKey(last.keyWithoutPrefix())};
}

PSIBASE_DISPATCH(Db)
