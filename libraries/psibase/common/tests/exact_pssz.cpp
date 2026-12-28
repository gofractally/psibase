// A hash is over the bytes received, and bytes that are not exactly a
// packing are refused (doc/consensus/header-v2.md, section 4: L2 and L3).
//
// The vectors: `refused` of doc/consensus/vectors/block-header-v2.json
// (23 byte strings that are not a header). The twins of the tests of
// rust/node/psinode-net/tests/block_header_v2.rs:
// bytes_that_are_not_exactly_a_packed_header_are_refused,
// an_id_is_of_the_bytes_received_and_bytes_that_are_not_exact_are_refused
// and, for a block and a signed block,
// a_block_a_signed_block_and_a_message_with_a_place_nobody_knows_are_refused
// (its messages are held in libraries/net/test).
//
// And what only this node needs shown: its guard walks the bytes where
// they lie, and the Rust node's reads, packs and compares. The last test
// holds the first to the second on every object the node guards.
//
// Built for wasm too (psibase-common-tests under the build's tester). There
// a refusal ends the program instead of throwing, so the lines that expect
// one are the native build's alone (#ifndef COMPILING_WASM).

#include <psibase/block.hpp>
#include <psibase/blockStore.hpp>
#include <psibase/exactPssz.hpp>

#include <catch2/catch_test_macros.hpp>
#include <catch2/matchers/catch_matchers_string.hpp>
#include <cstring>
#include <fstream>
#include <psio/pssz.hpp>
#include <psio/to_hex.hpp>
#include <rapidjson/document.h>
#include <string>
#include <vector>

using namespace psibase;

namespace
{
   rapidjson::Document load(const char* path)
   {
      std::ifstream in{path, std::ios::binary};
      REQUIRE(in.good());
      std::string text{std::istreambuf_iterator<char>{in}, std::istreambuf_iterator<char>{}};
      rapidjson::Document doc;
      doc.Parse(text.data(), text.size());
      REQUIRE(!doc.HasParseError());
      return doc;
   }

   std::vector<char> unhex(const rapidjson::Value& v)
   {
      std::string_view text{v.GetString(), v.GetStringLength()};
      auto             nibble = [](char ch) -> unsigned
      { return ch <= '9' ? ch - '0' : (ch | 0x20) - 'a' + 10; };
      std::vector<char> result;
      for (std::size_t i = 0; i + 1 < text.size(); i += 2)
         result.push_back(static_cast<char>(nibble(text[i]) * 16 + nibble(text[i + 1])));
      return result;
   }

   Checksum256 checksum(const rapidjson::Value& v)
   {
      auto        bytes = unhex(v);
      Checksum256 result;
      REQUIRE(bytes.size() == result.size());
      std::memcpy(result.data(), bytes.data(), result.size());
      return result;
   }

   std::size_t le32(const std::vector<char>& bytes, std::size_t at)
   {
      std::uint32_t value;
      std::memcpy(&value, bytes.data() + at, 4);
      return value;
   }
   void setLe32(std::vector<char>& bytes, std::size_t at, std::size_t n)
   {
      auto value = static_cast<std::uint32_t>(n);
      std::memcpy(bytes.data() + at, &value, 4);
   }
   void putLe32(std::vector<char>& out, std::size_t n)
   {
      for (int i = 0; i < 4; ++i)
         out.push_back(static_cast<char>(n >> (8 * i)));
   }

   Checksum256 hashOf(std::span<const char> bytes)
   {
      return sha256(bytes.data(), bytes.size());
   }

   // The id of a block whose hashed bytes are these
   Checksum256 idOf(std::span<const char> hashed, BlockNum num)
   {
      auto id = hashOf(hashed);
      for (int i = 0; i < 4; ++i)
         id[i] = static_cast<unsigned char>(num >> (24 - 8 * i));
      return id;
   }

   // A packed record with one more place after its own, as a later
   // program that knew one more member would pack it. `offsets`: where in
   // the fixed part the record's own offsets lie (each is four bytes
   // later then). By hand; nothing here asks the node.
   std::vector<char> withAPlace(const std::vector<char>&        packed,
                                const std::vector<std::size_t>& offsets,
                                const std::vector<char>&        tail)
   {
      const auto        fixed = le32(packed, 0);
      std::vector<char> out;
      putLe32(out, fixed + 4);
      out.insert(out.end(), packed.begin() + 4, packed.begin() + 4 + fixed);
      for (auto at : offsets)
      {
         REQUIRE(at + 4 <= fixed);
         setLe32(out, 4 + at, le32(out, 4 + at) + 4);
      }
      putLe32(out, packed.size() - 4 + 4);
      out.insert(out.end(), packed.begin() + 4 + fixed, packed.end());
      out.insert(out.end(), tail.begin(), tail.end());
      return out;
   }

   const std::vector<std::pair<const char*, std::vector<char>>> tails = {
       {"a number", {7, 0, 0, 0}},
       {"bytes", {1, 1, 2, 3, 4}},
       {"nothing", {}},
   };

   // What the Rust node's guard does: read, pack, compare
   template <typename T>
   bool readPackCompare(std::span<const char> bytes)
   {
      if (!psio::validate_pssz<T>(bytes).ok())
         return false;
      auto again = psio::to_pssz(psio::from_pssz<T>(psio::trusted{bytes}));
      return again.size() == bytes.size() &&
             std::memcmp(again.data(), bytes.data(), bytes.size()) == 0;
   }

   struct Tally
   {
      std::size_t exact    = 0;  // the bytes are the packing
      std::size_t readOnly = 0;  // a reader that skips reads them; they are not the packing
      std::size_t notRead  = 0;
   };

   // Holds the guard to the Rust rule on `bytes` and on bytes near them:
   // each byte changed, each word moved, bytes cut off and added.
   template <typename T>
   void heldToReadPackCompare(const std::vector<char>& bytes, Tally& tally)
   {
      auto one = [&](const std::vector<char>& candidate)
      {
         std::span<const char> span{candidate};
         const bool            expected = readPackCompare<T>(span);
         const bool            actual   = isExactPssz<T>(span);
         if (expected != actual)
         {
            // (said once for each, with the bytes, and not ten thousand
            // times without)
            INFO("bytes " << psio::to_hex(candidate));
            CHECK(actual == expected);
         }
         if (expected)
            ++tally.exact;
         else if (psio::validate_pssz<T>(span).ok())
            ++tally.readOnly;
         else
            ++tally.notRead;
      };
      one(bytes);
      for (std::size_t at = 0; at < bytes.size(); ++at)
      {
         for (int delta : {1, -1, 4, 0x80})
         {
            auto changed = bytes;
            changed[at]  = static_cast<char>(changed[at] + delta);
            one(changed);
         }
         auto zero = bytes;
         if (zero[at] != 0)
         {
            zero[at] = 0;
            one(zero);
         }
      }
      for (std::size_t at = 0; at + 4 <= bytes.size(); ++at)
      {
         for (int delta : {4, -4, 1, 8})
         {
            auto moved = bytes;
            setLe32(moved, at, le32(moved, at) + delta);
            one(moved);
         }
      }
      for (std::size_t cut = 1; cut <= 8 && cut <= bytes.size(); ++cut)
         one({bytes.begin(), bytes.end() - cut});
      for (const std::vector<char>& more :
           {std::vector<char>{0}, {0x2a}, {0, 0, 0, 0}, {7, 0, 0, 0}, {1, 1, 2, 3, 4}})
      {
         auto longer = bytes;
         longer.insert(longer.end(), more.begin(), more.end());
         one(longer);
      }
   }

   // A transaction with a member no node knows, as a later wallet could
   // sign it
   struct TransactionAndMore
   {
      Tapos                        tapos;
      std::vector<Action>          actions;
      std::vector<Claim>           claims;
      std::optional<std::uint32_t> more;
      PSIO_REFLECT(TransactionAndMore, tapos, actions, claims, more)
   };

   Transaction aTransaction(std::uint8_t fill)
   {
      Transaction trx;
      trx.actions.push_back(Action{.sender  = AccountNumber{"alice"},
                                   .service = AccountNumber{"tokens"},
                                   .method  = MethodNumber{"credit"},
                                   .rawData = std::vector<char>(12, static_cast<char>(fill))});
      // (the claim names its code by the 32 bytes of a hash)
      trx.claims.push_back(Claim{.verifier = hashOf(std::string_view{"code"}),
                                 .rawData  = {'k', 'e', 'y'}});
      return trx;
   }

   BlockHeader headerNamed(const rapidjson::Document& doc, std::string_view name)
   {
      for (const auto& c : doc["cases"].GetArray())
         if (name == c["name"].GetString())
            return psio::from_pssz<BlockHeader>(std::span<const char>{unhex(c["header"])});
      FAIL("no case " << name);
      return {};
   }

   // A block with every member the node knows, so that a place added is
   // one it does not know
   Block aFullBlock(const rapidjson::Document& doc)
   {
      Block block;
      block.header = headerNamed(doc, "previousDelta");
      block.proofs.emplace();
      block.failedEvents = std::vector<char>{1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0};
      block.deltaCommits = std::vector<DeltaCommit>{
          DeltaCommit{.producer = AccountNumber{"prod"},
                      .through  = 255,
                      .commit   = hashOf(std::string_view{"a commit"}),
                      .proof    = {9, 8, 7}}};
      return block;
   }
}  // namespace

// L3: the forms of `refused` are not headers. The file says so; the node
// is held to it at each function that takes a header's bytes.
TEST_CASE("exact bytes: bytes that are not exactly a packed header are refused",
          "[block][header-v2][exact]")
{
   using Catch::Matchers::Equals;
   auto        doc     = load(PSIBASE_BLOCK_HEADER_V2_VECTORS);
   const auto& refused = doc["refused"];
   REQUIRE(refused.IsArray());
   REQUIRE(refused.Size() == 23);
   int skipped = 0;
   for (const auto& form : refused.GetArray())
   {
      std::string name{form["name"].GetString()};
      INFO("form " << name);
      const auto bytes = unhex(form["bytes"]);
      const auto of    = unhex(form["of"]);
      CHECK(bytes != of);
      // The header it was made from is one
      REQUIRE(isExactPssz<BlockHeader>(of));
      CHECK(psio::to_pssz(exactPssz<BlockHeader>(of)) == of);
#ifndef COMPILING_WASM
      CHECK_NOTHROW(headerWithoutAuthCode(of));
      // The form is not: no bytes to hash, no id, no header. With the
      // text the Rust node gives.
      const std::string why = std::string("not a packed block header: ") + form["why"].GetString();
      CHECK_THROWS_WITH(headerWithoutAuthCode(bytes), Equals(why));
      CHECK_THROWS_WITH(packedHeaderBlockId(bytes), Equals(why));
      CHECK_THROWS_WITH(BlockInfo::fromPacked(bytes), Equals(why));
#else
      (void)headerWithoutAuthCode(of);
#endif
      CHECK(!isExactPssz<BlockHeader>(bytes));
#ifndef COMPILING_WASM
      CHECK_THROWS(exactPssz<BlockHeader>(bytes));
#endif
      // What makes it dangerous: a reader that skips reads the same
      // header from other bytes, whose hash is another. (The file says
      // which forms such a reader takes: psio's is one in both languages.)
      const bool read = psio::validate_pssz<BlockHeader>(std::span<const char>{bytes}).ok();
      CHECK(read == form["aReaderThatSkipsReadsIt"].GetBool());
      if (read)
      {
         ++skipped;
         CHECK(psio::to_pssz(psio::from_pssz<BlockHeader>(std::span<const char>{bytes})) == of);
         CHECK(hashOf(bytes) != hashOf(of));
#ifndef COMPILING_WASM
         CHECK_THROWS_WITH(exactPssz<BlockHeader>(bytes), Equals(std::string(notExactPssz)));
#endif
      }
#ifndef COMPILING_WASM
      else
      {
         CHECK_THROWS(psio::from_pssz<BlockHeader>(std::span<const char>{bytes}));
      }
#endif
   }
   // The forms with a sixth place, which nobody knows, are the ones a
   // plain reader takes. A fifth place is that of deploymentRoot: such a
   // reader knows it and takes neither an empty one at the end nor one
   // that is not 32 bytes. The eleventh is the claim with a longer fixed
   // part inside a record (`producersClaimWithALongerFixedPart`): a plain
   // reader takes it as it takes such a claim in a transaction.
   CHECK(skipped == 11);
}

// L2 on its own: with the guard off (a test's switch), bytes that are not
// the packing of what they hold are let in, and every id is still that of
// the bytes received, never of the header packed again. And with the
// guard on, each of those places refuses the same bytes. A header's
// bytes, a signed block's (what ForkDb::insert is given), a stored block
// row's.
TEST_CASE("exact bytes: an id is of the bytes received", "[block][header-v2][exact]")
{
   auto doc   = load(PSIBASE_BLOCK_HEADER_V2_VECTORS);
   int  shown = 0;
   for (const auto& form : doc["refused"].GetArray())
   {
      if (!form["aReaderThatSkipsReadsIt"].GetBool())
         continue;
      ++shown;
      std::string name{form["name"].GetString()};
      INFO("form " << name);
      const auto bytes  = unhex(form["bytes"]);
      const auto header = psio::from_pssz<BlockHeader>(std::span<const char>{bytes});
      // (none of these has authCode: what is hashed is the bytes)
      const auto received = idOf(bytes, header.blockNum);
      const auto repacked = BlockInfo{header}.blockId;
      CHECK(received != repacked);

      // The header inside a signed block and inside a stored row, as a
      // writer of those bytes would have put it there
      Block block;
      block.header = header;
      block.proofs.emplace();
      const auto exactSigned = psio::to_pssz(SignedBlock{block, {1, 2, 3}, std::nullopt});
      const auto exactHeader = psio::to_pssz(header);
      const auto grow        = bytes.size() - exactHeader.size();
      // the header's bytes replaced by the form's
      auto splice = [&](const std::vector<char>& whole, std::size_t at)
      {
         REQUIRE(std::memcmp(whole.data() + at, exactHeader.data(), exactHeader.size()) == 0);
         std::vector<char> out(whole.begin(), whole.begin() + at);
         out.insert(out.end(), bytes.begin(), bytes.end());
         out.insert(out.end(), whole.begin() + at + exactHeader.size(), whole.end());
         return out;
      };
      // SignedBlock: the fixed part at 4 holds the offsets of block and
      // signature. Block: at its own 4, those of header, transactions
      // and subjectiveData, then proofHash (32 bytes), then proofs.
      const auto blockAt  = 4 + le32(exactSigned, 4);
      const auto headerAt = blockAt + 4 + le32(exactSigned, blockAt + 4);
      auto       signedBytes = splice(exactSigned, headerAt);
      for (std::size_t at : {std::size_t{8}, blockAt + 8, blockAt + 12, blockAt + 48})
         setLe32(signedBytes, at, le32(signedBytes, at) + grow);
      auto row = toStored(block, std::nullopt);
      row      = splice(row, 5);
      setLe32(row, 1, bytes.size());

      // The guard: refused at each place
#ifndef COMPILING_WASM
      CHECK_THROWS(packedHeaderBlockId(bytes));
      CHECK_THROWS(BlockInfo::fromPacked(bytes));
#endif
      CHECK(!isExactPssz<SignedBlock>(signedBytes));
#ifndef COMPILING_WASM
      CHECK_THROWS(exactPssz<SignedBlock>(signedBytes));
      CHECK_THROWS(packedHeaderBlockId(packedSignedBlockHeaderBytes(signedBytes)));
      CHECK_THROWS(storedBlockId(row));
      CHECK_THROWS(storedHeader(row));
      CHECK_THROWS(fromStored(row));
#endif
      // (and of a packed block this program holds, which is how the node
      // has the block when it is given to ForkDb::insert)
      {
         psio::shared_pssz<SignedBlock> held{std::span<const char>{signedBytes}};
         CHECK(!isExactPssz(held));
      }

      // L2: with the guard off the same bytes are read, and the id is
      // theirs
      {
         ExactGuardOffForATest off;
         CHECK(packedHeaderBlockId(bytes) == received);
         auto info = BlockInfo::fromPacked(bytes);
         CHECK(info.blockId == received);
         CHECK(psio::to_pssz(info.header) == exactHeader);
         auto read = exactPssz<SignedBlock>(signedBytes);
         CHECK(psio::to_pssz(read.block.header) == exactHeader);
         auto inside = packedSignedBlockHeaderBytes(signedBytes);
         CHECK(std::vector<char>(inside.begin(), inside.end()) == bytes);
         CHECK(packedHeaderBlockId(inside) == received);
         CHECK(storedBlockId(row) == received);
         CHECK(psio::to_pssz(storedHeader(row)) == exactHeader);
         psio::shared_pssz<SignedBlock> held{std::span<const char>{signedBytes}};
         CHECK(isExactPssz(held));
         CHECK(packedHeaderBlockId(packedSignedBlockHeaderBytes(psio::bytes(held))) == received);
      }
#ifndef COMPILING_WASM
      // (and the guard is on again)
      CHECK_THROWS(packedHeaderBlockId(bytes));
#endif
   }
   CHECK(shown == 11);

   // The headers of the file, with authCode too: the id of the bytes as
   // they lie in a signed block and in a stored row is the file's
   for (const auto& c : doc["cases"].GetArray())
   {
      INFO("case " << c["name"].GetString());
      const auto packed = unhex(c["header"]);
      Block      block;
      block.header = psio::from_pssz<BlockHeader>(std::span<const char>{packed});
      block.proofs.emplace();
      const auto signedBytes =
          psio::to_pssz(SignedBlock{block, {1}, std::vector<char>{2}});
      CHECK(isExactPssz<SignedBlock>(signedBytes));
      auto inside = packedSignedBlockHeaderBytes(signedBytes);
      CHECK(std::vector<char>(inside.begin(), inside.end()) == packed);
      CHECK(packedHeaderBlockId(inside) == checksum(c["id"]));
      const auto packedBlock = psio::to_pssz(block);
      auto       inBlock     = packedBlockHeaderBytes(packedBlock);
      CHECK(std::vector<char>(inBlock.begin(), inBlock.end()) == packed);
      CHECK(storedBlockId(toStored(block)) == checksum(c["id"]));
      CHECK(BlockInfo::fromPacked(packed).blockId == checksum(c["id"]));
      // (a header without authCode is hashed where it lies: no copy)
      std::vector<char> storage;
      auto              hashed = headerWithoutAuthCode(packed, storage);
      CHECK((hashed.data() == packed.data()) == !c["hasAuthCode"].GetBool());
      CHECK(std::vector<char>(hashed.begin(), hashed.end()) == unhex(c["hashed"]));
   }
#ifndef COMPILING_WASM
   // Bytes that have no member where a block's header would lie
   CHECK_THROWS(packedBlockHeaderBytes(std::vector<char>{}));
   CHECK_THROWS(packedBlockHeaderBytes(std::vector<char>{8, 0, 0, 0, 9, 0, 0, 0, 8, 0, 0, 0}));
   CHECK_THROWS(
       packedSignedBlockHeaderBytes(std::vector<char>{8, 0, 0, 0, 8, 0, 0, 0, 99, 0, 0, 0}));
#endif
}

// L3 around the header: a block and a signed block with a place no node
// knows after their own, holding a number, bytes or nothing. A reader
// that skips reads each as the object without the place; the node refuses
// each.
TEST_CASE("exact bytes: a block and a signed block with a place nobody knows are refused",
          "[block][header-v2][exact]")
{
   using Catch::Matchers::Equals;
   auto              doc   = load(PSIBASE_BLOCK_HEADER_V2_VECTORS);
   const Block       block = aFullBlock(doc);
   const SignedBlock signedBlock{block, {1, 2, 3}, std::vector<char>{9}};
   const auto        packedBlock  = psio::to_pssz(block);
   const auto        packedSigned = psio::to_pssz(signedBlock);
   REQUIRE(isExactPssz<Block>(packedBlock));
   REQUIRE(isExactPssz<SignedBlock>(packedSigned));
   // the offsets of a Block: header, transactions, subjectiveData, then
   // proofHash (32 bytes), then the places there are
   std::vector<std::size_t> blockOffsets{0, 4, 8};
   for (std::size_t at = 44; at < le32(packedBlock, 0); at += 4)
      blockOffsets.push_back(at);
   // of a SignedBlock: block, signature, auxConsensusData
   std::vector<std::size_t> signedOffsets;
   for (std::size_t at = 0; at < le32(packedSigned, 0); at += 4)
      signedOffsets.push_back(at);
#ifndef COMPILING_WASM
   const std::string notExact{notExactPssz};
#endif
   for (const auto& [name, tail] : tails)
   {
      INFO("a place that holds " << name);
      // a Block
      auto bytes = withAPlace(packedBlock, blockOffsets, tail);
      REQUIRE(psio::validate_pssz<Block>(std::span<const char>{bytes}).ok());
      CHECK(psio::to_pssz(psio::from_pssz<Block>(std::span<const char>{bytes})) == packedBlock);
      CHECK(!isExactPssz<Block>(bytes));
#ifndef COMPILING_WASM
      CHECK_THROWS_WITH(exactPssz<Block>(bytes), Equals(notExact));
#endif
      // a SignedBlock
      auto outer = withAPlace(packedSigned, signedOffsets, tail);
      REQUIRE(psio::validate_pssz<SignedBlock>(std::span<const char>{outer}).ok());
      CHECK(psio::to_pssz(psio::from_pssz<SignedBlock>(std::span<const char>{outer})) ==
            packedSigned);
      CHECK(!isExactPssz<SignedBlock>(outer));
#ifndef COMPILING_WASM
      CHECK_THROWS_WITH(exactPssz<SignedBlock>(outer), Equals(notExact));
#endif
      psio::shared_pssz<SignedBlock> held{std::span<const char>{outer}};
      CHECK(!isExactPssz(held));
      // a SignedBlock whose Block has the place: the block's bytes put
      // where the block lies, and the offsets after it that much later
      {
         const auto        blockAt = 4 + le32(packedSigned, 4);
         std::vector<char> inner(packedSigned.begin(), packedSigned.begin() + blockAt);
         inner.insert(inner.end(), bytes.begin(), bytes.end());
         inner.insert(inner.end(), packedSigned.begin() + blockAt + packedBlock.size(),
                      packedSigned.end());
         for (std::size_t at : {std::size_t{8}, std::size_t{12}})
            setLe32(inner, at, le32(inner, at) + (bytes.size() - packedBlock.size()));
         REQUIRE(psio::validate_pssz<SignedBlock>(std::span<const char>{inner}).ok());
         CHECK(psio::to_pssz(psio::from_pssz<SignedBlock>(std::span<const char>{inner})) ==
               packedSigned);
         CHECK(!isExactPssz<SignedBlock>(inner));
#ifndef COMPILING_WASM
         CHECK_THROWS_WITH(exactPssz<SignedBlock>(inner), Equals(notExact));
#endif
      }
   }
}

// What the guard does not reach, and the Rust node's does not either
// (header-v2.md, "What L3 does not reach"): the inside of a transaction.
// A block carries a transaction as the bytes that were signed; its id and
// its signatures are over them. A transaction with a member no node
// knows is another transaction, not another spelling of one, and a block
// that holds it is taken.
TEST_CASE("exact bytes: the inside of a transaction is not held to exactness",
          "[block][header-v2][exact]")
{
   auto               doc = load(PSIBASE_BLOCK_HEADER_V2_VECTORS);
   const Transaction  plain = aTransaction(7);
   TransactionAndMore more{plain.tapos, plain.actions, plain.claims, 7};
   const auto         packedPlain = psio::to_pssz(plain);
   const auto         packedMore  = psio::to_pssz(more);
   REQUIRE(packedMore != packedPlain);
   // a reader that skips reads the transaction; its bytes are not the
   // packing of what is read
   REQUIRE(psio::validate_pssz<Transaction>(std::span<const char>{packedMore}).ok());
   CHECK(psio::to_pssz(psio::from_pssz<Transaction>(std::span<const char>{packedMore})) ==
         packedPlain);
   CHECK(!isExactPssz<Transaction>(packedMore));

   Block block = aFullBlock(doc);
   block.transactions.push_back(psio::shared_pssz<Transaction>{plain});
   block.transactions.push_back(
       psio::shared_pssz<Transaction>{std::span<const char>{packedMore}});
   block.subjectiveData.resize(2);
   block.proofs->resize(2);
   const SignedBlock signedBlock{block, {1, 2, 3}, std::nullopt};
   const auto        packedBlock  = psio::to_pssz(block);
   const auto        packedSigned = psio::to_pssz(signedBlock);
   const auto        packedList   = psio::to_pssz(block.transactions);

   // The block is exactly its packing by the Rust rule, and by this
   // node's guard
   CHECK(readPackCompare<Block>(packedBlock));
   CHECK(readPackCompare<SignedBlock>(packedSigned));
   CHECK(isExactPssz<Block>(packedBlock));
   CHECK(isExactPssz<SignedBlock>(packedSigned));
   CHECK(isExactPssz<std::vector<psio::shared_pssz<Transaction>>>(packedList));
   CHECK(isExactPssz(psio::shared_pssz<SignedBlock>{signedBlock}));
   // The transaction comes through as it was signed
   auto read = exactPssz<SignedBlock>(packedSigned);
   REQUIRE(read.block.transactions.size() == 2);
   CHECK(std::vector<char>(psio::bytes(read.block.transactions[1]).begin(),
                           psio::bytes(read.block.transactions[1]).end()) == packedMore);
   // and through the block log
   auto stored = fromStored(toStored(block));
   REQUIRE(stored.transactions.size() == 2);
   CHECK(psio::to_pssz(stored) == packedBlock);
   // psio's exact validation of the type itself would walk into the
   // transaction and refuse the block: that is the difference ExactShape
   // takes out
   CHECK(!psio::validate_strict<Block>(psio::pssz{}, std::span<const char>{packedBlock}).ok());
   CHECK(!psio::validate_strict<SignedBlock>(psio::pssz{}, std::span<const char>{packedSigned})
              .ok());
   // The bytes of a transaction that are not a transaction at all are
   // still refused, in a block and in a stored part
   {
      auto bad = packedList;
      // (the list's one offset table, then the first transaction: its
      // fixed size made one that no transaction has)
      const auto first = le32(bad, 0);
      setLe32(bad, first, 3);
      CHECK(!isExactPssz<std::vector<psio::shared_pssz<Transaction>>>(bad));
      CHECK(!readPackCompare<std::vector<psio::shared_pssz<Transaction>>>(bad));
   }
}

// This node's guard walks the bytes where they lie; the Rust node's
// reads, packs and compares. Here the first is held to the second, on the
// objects the node guards and on thousands of byte strings near each:
// every byte changed, every word moved, bytes cut off and added. One
// disagreement is two nodes that differ on which bytes are a block.
TEST_CASE("exact bytes: the guard says what read-pack-compare says",
          "[block][header-v2][exact][exact-cross]")
{
   auto  headers  = load(PSIBASE_BLOCK_HEADER_V2_VECTORS);
   auto  sections = load(PSIBASE_BLOCK_SECTIONS_VECTORS);
   auto  attest   = load(PSIBASE_DELTA_ATTEST_VECTORS);
   Tally tally;

   // Headers: every case of the file, every form that is refused
   for (const auto& c : headers["cases"].GetArray())
      heldToReadPackCompare<BlockHeader>(unhex(c["header"]), tally);
   for (const auto& form : headers["refused"].GetArray())
      heldToReadPackCompare<BlockHeader>(unhex(form["bytes"]), tally);

   // A commit to a delta set, alone and in a list; the forms that are
   // not one
   heldToReadPackCompare<DeltaCommit>(unhex(attest["commit"]["packed"]), tally);
   for (const auto& form : attest["notExact"].GetArray())
   {
      heldToReadPackCompare<DeltaCommit>(unhex(form["commit"]), tally);
      heldToReadPackCompare<std::vector<DeltaCommit>>(unhex(form["deltaCommits"]), tally);
   }

   // Blocks: one with every member and two transactions, one of them
   // with a member no node knows; alone, signed, and its parts as a
   // stored block has them
   Block block = aFullBlock(headers);
   {
      const Transaction  plain = aTransaction(3);
      TransactionAndMore more{plain.tapos, plain.actions, plain.claims, 9};
      block.transactions.push_back(psio::shared_pssz<Transaction>{plain});
      block.transactions.push_back(
          psio::shared_pssz<Transaction>{std::span<const char>{psio::to_pssz(more)}});
      block.subjectiveData = {{}, {{'s'}}};
      block.proofs         = std::vector<std::vector<std::vector<char>>>{{{'p', 'q'}}, {}};
   }
   const auto packedBlock = psio::to_pssz(block);
   heldToReadPackCompare<Block>(packedBlock, tally);
   heldToReadPackCompare<SignedBlock>(
       psio::to_pssz(SignedBlock{block, {1, 2, 3}, std::vector<char>{9}}), tally);
   heldToReadPackCompare<std::vector<psio::shared_pssz<Transaction>>>(
       psio::to_pssz(block.transactions), tally);
   heldToReadPackCompare<std::vector<std::vector<std::vector<char>>>>(
       psio::to_pssz(block.subjectiveData), tally);
   heldToReadPackCompare<std::vector<std::vector<std::vector<char>>>>(psio::to_pssz(*block.proofs),
                                                                      tally);
   // ... with a place after its own
   {
      std::vector<std::size_t> offsets{0, 4, 8};
      for (std::size_t at = 44; at < le32(packedBlock, 0); at += 4)
         offsets.push_back(at);
      for (const auto& [name, tail] : tails)
         heldToReadPackCompare<Block>(withAPlace(packedBlock, offsets, tail), tally);
   }
   // The blocks of the vectors
   for (const auto& b : sections["blocks"].GetArray())
   {
      heldToReadPackCompare<Block>(unhex(b["block"]), tally);
      heldToReadPackCompare<Block>(unhex(b["blockWithoutProofs"]), tally);
      heldToReadPackCompare<SignedBlock>(unhex(b["signedBlock"]), tally);
   }

   INFO("exact " << tally.exact << ", read by a reader that skips and not exact "
                 << tally.readOnly << ", not read " << tally.notRead);
   // The test has all three kinds before it, many times over
   CHECK(tally.exact >= 20);
   CHECK(tally.readOnly >= 100);
   CHECK(tally.notRead >= 1000);
}
