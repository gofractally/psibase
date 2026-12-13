#include <services/system/Db.hpp>

#include <psibase/dispatch.hpp>
#include <psibase/indexRequests.hpp>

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
      else if (db == DbId::service && sender == AccountNumber{"packages"})
      {
         // THE PACKAGE MANAGER'S READ: `packages` records each service's
         // schema and lets a new one declare a table number it did not
         // have, or change a table's row type or its indexes, only when
         // nothing is stored under that number. It finds that out by
         // reading under the service's prefix. Read only, and the
         // `service` database only.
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
   else if (eventsThread(db))
   {
      // AN INDEX THREAD'S DATABASE, FROM OUTSIDE THE THREAD
      // (gofractally/psibase#2405): what an app's index service keeps for
      // its queries. Read only, and by the read rule of `service`: a
      // caller reads the rows under its own account and under the other
      // sub-accounts of the same primary account (an app's query service,
      // `app+1`, reads what its index service, `app+2`, wrote), and
      // nothing of another app. The node gives the database as the block
      // before left it and lets only the index thread itself write.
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
// into memory: only the bytes wanted are copied out of it (kvGet with an
// offset, into a buffer of that size; it answers with the row's size): the
// few that say where the header is, and the header. Each is a lookup of its
// own: the node keeps nothing of a row between calls.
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

      // Copies the bytes of the row of `blockNum` from `offset` into `dest`,
      // as many as the row has there and `dest` holds. The size of the row,
      // or `missing`.
      std::uint32_t copy(BlockNum blockNum, std::span<char> dest, std::uint32_t offset) const
      {
         auto key  = blockKey(blockNum);
         auto size = raw::kvGet(handle, key.data(), key.size(), dest.data(), dest.size(), offset);
         return size < 0 ? missing : static_cast<std::uint32_t>(size);
      }

      struct Found
      {
         std::uint32_t size;    // of the row
         RowSlice      header;  // where the header is in it
      };

      // The size of the row of `blockNum` and where its header is
      std::optional<Found> find(BlockNum blockNum) const
      {
         std::array<char, blockLogHeaderPrefix> prefix;
         auto                                   rowSize = copy(blockNum, prefix, 0);
         if (rowSize == missing)
            return std::nullopt;
         auto have  = std::min<std::uint32_t>(rowSize, prefix.size());
         auto slice = blockLogHeaderSlice(std::span<const char>{prefix.data(), have}, rowSize);
         check(slice.has_value() && slice->size > 0, "block log row is not a block");
         return Found{rowSize, *slice};
      }

      // The header of `blockNum`, which `found` is the place of
      std::vector<char> header(BlockNum blockNum, const Found& found) const
      {
         std::vector<char> result(found.header.size);
         copy(blockNum, result, found.header.offset);
         return result;
      }

      // The header of `blockNum` and the size of its row, without its id
      std::optional<BlockHeaderRead> read(BlockNum blockNum) const
      {
         auto found = find(blockNum);
         if (!found)
            return std::nullopt;
         BlockHeaderRead result;
         result.size   = found->size;
         result.header = header(blockNum, *found);
         return result;
      }

      // The id of `blockNum`, which the log holds. A block's id is a hash
      // of its header (BlockInfo). It is not worked out here: the block
      // after names it (`previous`), and for the newest block the status
      // row has it.
      Checksum256 idOf(BlockNum blockNum, const BlockHeaderRead& block) const
      {
         if (auto next = find(blockNum + 1))
         {
            std::array<char, packedHeaderPreviousEnd> start;
            check(next->header.size >= start.size(), "block log row is not a block");
            copy(blockNum + 1, start, next->header.offset);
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
      auto found = log.find(blockNum);
      if (!found)
         break;
      if (!result.empty() && bytes + found->header.size > maxBlockHeaderBytes)
         break;
      BlockHeaderRead read;
      read.size   = found->size;
      read.header = log.header(blockNum, *found);
      bytes += found->header.size;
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
