#pragma once

#include <psibase/Service.hpp>
#include <psibase/Table.hpp>
#include <psibase/nativeTables.hpp>
#include <cstdint>
#include <optional>
#include <vector>

namespace SystemService
{
   /// What any service may have of a block in the block log: its header and
   /// how large the block is. Nothing of its body.
   struct BlockHeaderRead
   {
      /// The block's id (a hash of its header that begins with its number)
      psibase::Checksum256 id;
      /// The packed `psibase::BlockHeader`
      std::vector<char> header;
      /// The bytes of the block's row as this node stores it
      std::uint32_t size = 0;
      PSIO_REFLECT(BlockHeaderRead, id, header, size)
   };

   /// The oldest and the newest block the block log holds
   struct BlockLogRange
   {
      psibase::BlockNum first = 0;
      psibase::BlockNum last  = 0;
      PSIO_REFLECT(BlockLogRange, first, last)
   };

   struct Db : psibase::Service
   {
      static constexpr auto   service = psibase::AccountNumber{"db"};
      static constexpr auto   flags   = psibase::CodeRow::isPrivileged;
      psibase::UniqueKvHandle open(psibase::DbId                       db,
                                   psio::pssz_view<std::vector<char>> prefix,
                                   psibase::KvMode                     mode);

      // A BLOCK'S HEADER IS PUBLIC; ITS BODY IS NOT.
      //
      // The three reads below are open to every caller: nothing is refused
      // by who asks. They give a block's header (number, id, previous, time,
      // producer, term, commit number, the hashes the header carries, a
      // consensus it announces) and the size of the stored block, and
      // never a row: no transaction, action, sender or signature. Rows of
      // the block log themselves are given to no service (`open` refuses
      // DbId::blockLog to all but privileged services).
      //
      // The block log is a node's own record, so they answer only where a
      // service may read it: in a query (RPC), not in a transaction.

      /// The header of block `blockNum`, or nothing if the block log does
      /// not hold that block.
      std::optional<BlockHeaderRead> blockHeader(psibase::BlockNum blockNum);

      /// The headers of up to `count` blocks from `first` on, in order. It
      /// stops at the first block the log does not hold, after
      /// `maxBlockHeaders` blocks, and once the headers copied come to
      /// `maxBlockHeaderBytes` (always at least one block, if `first` is
      /// there): ask again from the block after the last one returned.
      std::vector<BlockHeaderRead> blockHeaders(psibase::BlockNum first, std::uint32_t count);

      /// The oldest and the newest block the log holds, or nothing if it is
      /// empty.
      std::optional<BlockLogRange> blockRange();

      static constexpr std::uint32_t maxBlockHeaders     = 1024;
      static constexpr std::uint32_t maxBlockHeaderBytes = 1024 * 1024;
   };
   PSIO_REFLECT(Db,
                method(open, db, prefix, mode),
                method(blockHeader, blockNum),
                method(blockHeaders, first, count),
                method(blockRange))
}  // namespace SystemService
