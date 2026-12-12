#pragma once

#include <psibase/exactPssz.hpp>
#include <psibase/nativeTables.hpp>
#include <psio/key.hpp>
#include <psio/pssz.hpp>
#include <algorithm>
#include <set>
#include <span>
#include <string_view>

namespace psibase::snapshot
{
   // The rows of the node's own database (nativeSubjective, 65) that a
   // snapshot file may bring: the rule of the format
   // (rust/node/psinode/SNAPSHOT-AND-BLOCKLOG.md, "Rows of 65: the rule of
   // the format"; gofractally/psibase#2284).
   //
   // The node's own database is under no signature and no checksum, and it
   // holds the code of the node's local services, what the node is to run,
   // and its settings. So a file brings one kind of row and no other: the
   // data of a block (BlockDataRow) of one of `blocks`, under exactly the
   // key of that block's data, with a value that is exactly the packing of
   // a row of that block's id. A file with any other row of this database
   // is refused whole, with `notBlockData` and the row's key in upper-case
   // hex.
   //
   // `blocks`: the ids of the blocks the block log holds, once the file's
   // rows of the log are handled, at the numbers the file names (for the
   // loader); the one block whose data is written (for the program that
   // makes a file).
   //
   // The same in every place: load-snapshot, create-snapshot, and the Rust
   // node (psinode::load_snapshot::is_block_data_of).
   // doc/consensus/vectors/snapshot-own-rows.json pins it for both test
   // suites.
   inline bool isBlockDataOf(const std::set<Checksum256>& blocks,
                             std::span<const char>        key,
                             std::span<const char>        value)
   {
      if (!isExactPssz<BlockDataRow>(value))
         return false;
      const auto id = psio::from_pssz<BlockDataRow>(psio::trusted{value}).blockId;
      if (!blocks.contains(id))
         return false;
      const auto expected = psio::to_key(blockDataKey(id));
      return std::ranges::equal(key, expected);
   }

   // What the loader says of a file it refuses for such a row, before the
   // row's key
   inline constexpr std::string_view notBlockData =
       "the snapshot holds a row of the node's own database that is not the data of one of its "
       "blocks: key ";
}  // namespace psibase::snapshot
