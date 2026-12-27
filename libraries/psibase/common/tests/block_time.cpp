// A block's time in the header and in the status row
// (gofractally/psibase#2581): 4 bytes of whole seconds where there were 8 of
// microseconds. The bytes of a header as this program packs it, and what its
// readers make of a status row that a node wrote before the change: no chain
// or stored block of before is to be read as one of after.
//
// Built for wasm too (psibase-common-tests under the build's tester). There
// a refusal ends the program instead of throwing, so the lines that expect
// one are the native build's alone (#ifndef COMPILING_WASM).

#include <psibase/block.hpp>
#include <psibase/exactPssz.hpp>
#include <psibase/nativeTables.hpp>

#include <catch2/catch_test_macros.hpp>
#include <cstdint>
#include <cstring>
#include <optional>
#include <psio/pssz.hpp>
#include <span>
#include <string>
#include <utility>
#include <vector>

using namespace psibase;

namespace
{
   // The header, the block info and the status row as they were before the
   // change: the same members in the same order, the time a signed 64-bit
   // count of microseconds.
   struct HeaderBefore
   {
      Checksum256                                 previous = {};
      BlockNum                                    blockNum = 0;
      TimePointUSec                               time;
      AccountNumber                               producer;
      TermNum                                     term            = 0;
      BlockNum                                    commitNum       = 0;
      Checksum256                                 consensusState  = {};
      Checksum256                                 trxHash         = {};
      Checksum256                                 eventMerkleRoot = {};
      std::optional<Consensus>                    newConsensus;
      std::optional<std::vector<BlockHeaderCode>> authCode;
      std::optional<StateDeltaRef>                previousDelta;
      std::optional<DeltaSetRef>                  deltaSet;
      PSIO_REFLECT(HeaderBefore,
                   previous,
                   blockNum,
                   time,
                   producer,
                   term,
                   commitNum,
                   consensusState,
                   trxHash,
                   eventMerkleRoot,
                   newConsensus,
                   authCode,
                   previousDelta,
                   deltaSet)
   };
   struct InfoBefore
   {
      HeaderBefore header;
      Checksum256  blockId = {};
      PSIO_REFLECT(InfoBefore, header, blockId)
   };
   struct StatusBefore
   {
      Checksum256               chainId = {};
      HeaderBefore              current;
      std::optional<InfoBefore> head;
      JointConsensus            consensus;
      std::optional<bool>       debug;
      PSIO_REFLECT(StatusBefore, chainId, current, head, consensus, debug)
   };

   std::uint32_t le32(const std::vector<char>& bytes, std::size_t at)
   {
      std::uint32_t value;
      REQUIRE(at + 4 <= bytes.size());
      std::memcpy(&value, bytes.data() + at, 4);
      return value;
   }
   Checksum256 hashOf(std::uint8_t fill)
   {
      Checksum256 result;
      std::memset(result.data(), fill, result.size());
      return result;
   }

   constexpr std::uint32_t newYear = 1767225600;  // 2026-01-01T00:00:00Z

   // A header of before, of block `num`, with the id of the block before it
   HeaderBefore headerBefore(BlockNum num, std::int64_t seconds, bool hashes)
   {
      HeaderBefore header;
      header.previous  = hashOf(0x11);
      header.blockNum  = num;
      header.time      = TimePointUSec{MicroSeconds{seconds * 1'000'000}};
      header.producer  = AccountNumber{"firstprod"};
      header.term      = 3;
      header.commitNum = num - 1;
      if (hashes)
      {
         header.consensusState  = hashOf(0x22);
         header.trxHash         = hashOf(0x33);
         header.eventMerkleRoot = hashOf(0x44);
      }
      return header;
   }
   // The status row a node of before held after block `num`: the head, and
   // the block under way (the head's header with the next number and
   // second)
   StatusBefore statusBefore(bool hashes, bool withDelta, bool withDebug)
   {
      StatusBefore row;
      row.chainId = hashOf(0x55);
      auto head   = headerBefore(9, newYear, hashes);
      if (withDelta)
         head.previousDelta = StateDeltaRef{.id = hashOf(0x66), .size = 1234};
      row.head.emplace();
      row.head->header     = head;
      row.head->blockId    = hashOf(0x77);
      row.current          = head;
      row.current.previous = row.head->blockId;
      row.current.blockNum = 10;
      row.current.time     = head.time + Seconds{1};
      if (withDebug)
         row.debug = false;
      return row;
   }
}  // namespace

TEST_CASE("block time: the header's fixed part is 152 bytes, 4 of them the time")
{
   BlockHeader header;
   header.previous        = hashOf(0x11);
   header.blockNum        = 9;
   header.time            = BlockTime{seconds32(newYear)};
   header.producer        = AccountNumber{"firstprod"};
   header.term            = 3;
   header.commitNum       = 8;
   header.consensusState  = hashOf(0x22);
   header.trxHash         = hashOf(0x33);
   header.eventMerkleRoot = hashOf(0x44);
   const auto packed      = psio::to_pssz(header);
   // The size of the fixed part, then the members every header has
   REQUIRE(packed.size() == 4 + 152);
   CHECK(le32(packed, 0) == 152);
   CHECK(le32(packed, 4 + 32) == 9);
   CHECK(le32(packed, 4 + 36) == newYear);
   std::uint64_t producer;
   std::memcpy(&producer, packed.data() + 4 + 40, 8);
   CHECK(producer == header.producer.value);
   CHECK(le32(packed, 4 + 48) == 3);
   CHECK(le32(packed, 4 + 52) == 8);
   CHECK(std::memcmp(packed.data() + 4 + 56, header.consensusState.data(), 32) == 0);
   CHECK(std::memcmp(packed.data() + 4 + 88, header.trxHash.data(), 32) == 0);
   CHECK(std::memcmp(packed.data() + 4 + 120, header.eventMerkleRoot.data(), 32) == 0);
   CHECK(isExactPssz<BlockHeader>(packed));

   // The same header before the change: 4 bytes more, and no header now
   const auto before = psio::to_pssz(headerBefore(9, newYear, true));
   REQUIRE(before.size() == 4 + 156);
   CHECK(le32(before, 0) == 156);
   CHECK_FALSE(isExactPssz<BlockHeader>(before));
}

// No chain or stored block of before the change is read as one of after.
// What stands in the way is the header: its fixed part was 4 bytes longer,
// so a reader now finds every member after the time 4 bytes early, and
// takes the last four bytes of eventMerkleRoot for the place of
// newConsensus. Whatever those four bytes are, and whichever of its
// optional members the header has, none of this program's readers takes
// the bytes for a header: not the reader that validates, not the exact
// one, and not the one that trusts its bytes, which is the one a node
// reads its own rows with (Database::kvGet). So a status row of before,
// which always holds a header (`current`), is refused where a node first
// reads it, with "pssz: invalid record payload offset" (or, if the last
// four bytes of that root happen to be the one value in 2^32 that is a
// place, with another of PSSZ's refusals).
TEST_CASE("block time: a header or a status row of before the change is not read as one of now")
{
#ifndef COMPILING_WASM
   const std::string_view refusal = "pssz: invalid record payload offset";
#endif
   auto trusted = [](const auto& bytes, auto&& read) -> std::string
   {
#ifndef COMPILING_WASM
      try
      {
         read(psio::trusted{std::span<const char>{bytes}});
      }
      catch (std::exception& e)
      {
         return e.what();
      }
#else
      // (the wasm build gives it only bytes that are read)
      read(psio::trusted{std::span<const char>{bytes}});
#endif
      return "(read)";
   };
#ifndef COMPILING_WASM
   for (int shape = 0; shape < 16; ++shape)
   {
      auto header = headerBefore(9, newYear, true);
      if (shape & 1)
         header.newConsensus.emplace();
      if (shape & 2)
         header.authCode.emplace();
      if (shape & 4)
         header.previousDelta = StateDeltaRef{.id = hashOf(0x66), .size = 1234};
      if (shape & 8)
         header.deltaSet = DeltaSetRef{.through = 8, .id = hashOf(0x67)};
      auto bytes = psio::to_pssz(header);
      INFO("header of before with optional members " << shape << ", " << bytes.size() << " bytes");
      // (it is a header of before)
      REQUIRE(psio::validate_pssz<HeaderBefore>(std::span<const char>{bytes}).ok());
      int taken = 0, otherWords = 0;
      for (std::uint32_t tail = 0; tail <= bytes.size() + 16; ++tail)
      {
         std::memcpy(bytes.data() + 4 + 152, &tail, 4);
         const auto said = trusted(bytes, [](auto b) { (void)psio::from_pssz<BlockHeader>(b); });
         if (psio::validate_pssz<BlockHeader>(std::span<const char>{bytes}).ok() ||
             isExactPssz<BlockHeader>(bytes) || !said.starts_with("pssz: "))
            ++taken;
         // One value gets other words from the reader that trusts: the
         // one that is where the fixed part of before ended. It is
         // refused all the same (a place that holds nothing, or bytes
         // that are no optional member).
         if (said != refusal)
         {
            ++otherWords;
            CHECK(tail == le32(bytes, 0));
         }
      }
      CHECK(taken == 0);
      CHECK(otherWords == 1);
      // The values at the other end of the 32 bits, where a place added to
      // the start of the fixed part or to a size would wrap to one inside
      // the bytes: the last 1024, and the middle of the range
      int  takenHigh = 0;
      auto high      = [&](std::uint32_t tail)
      {
         std::memcpy(bytes.data() + 4 + 152, &tail, 4);
         const auto said = trusted(bytes, [](auto b) { (void)psio::from_pssz<BlockHeader>(b); });
         if (psio::validate_pssz<BlockHeader>(std::span<const char>{bytes}).ok() ||
             isExactPssz<BlockHeader>(bytes) || !said.starts_with("pssz: "))
            ++takenHigh;
      };
      for (std::uint32_t back = 1; back <= 1024; ++back)
         high(0u - back);
      for (std::uint32_t tail : {0x7fff'fffeu, 0x7fff'ffffu, 0x8000'0000u, 0x8000'0001u})
         high(tail);
      CHECK(takenHigh == 0);
   }
#endif
   // The status row: with and without a head, hashes of zeros or not, the
   // head's header with a previousDelta or not, `debug` there or not
   for (int shape = 0; shape < 16; ++shape)
   {
      auto row = statusBefore(shape & 1, shape & 2, shape & 4);
      if (shape & 8)
         row.head.reset();
      const auto bytes = psio::to_pssz(row);
      INFO("status row of before, shape " << shape << ", " << bytes.size() << " bytes");
      REQUIRE(psio::validate_pssz<StatusBefore>(std::span<const char>{bytes}).ok());
      CHECK_FALSE(psio::validate_pssz<StatusRow>(std::span<const char>{bytes}).ok());
      CHECK_FALSE(isExactPssz<StatusRow>(bytes));
#ifndef COMPILING_WASM
      CHECK(trusted(bytes, [](auto b) { (void)psio::from_pssz<StatusRow>(b); }) == refusal);
#endif
   }
   // (the row as it is now reads, by the same three)
   {
      StatusRow row;
      row.chainId = hashOf(0x55);
      row.head.emplace();
      row.head->header.blockNum = 9;
      row.head->header.time     = BlockTime{seconds32(newYear)};
      row.head->blockId         = hashOf(0x77);
      row.current               = row.head->header;
      row.current.blockNum      = 10;
      row.current.time          = BlockTime{seconds32(newYear + 1)};
      const auto bytes          = psio::to_pssz(row);
      CHECK(psio::validate_pssz<StatusRow>(std::span<const char>{bytes}).ok());
      CHECK(isExactPssz<StatusRow>(bytes));
      CHECK(trusted(bytes, [](auto b) { (void)psio::from_pssz<StatusRow>(b); }) == "(read)");
   }
}
