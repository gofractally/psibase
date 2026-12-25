// The proof that a transaction is in a block (gofractally/psibase#3278,
// packages/system/Transact/include/services/system/InclusionProof.hpp):
// the record, the one function that makes it and the one that checks it,
// on blocks put together here by hand. What is expected is built here
// from the issue's text: the leaves, the nodes and each step of the fold
// are hashed in this file, the block's id is the node's own
// (psibase::BlockInfo).
//
// The cases are also doc/consensus/vectors/inclusion-proof.json, which the
// readers in other languages are held to: this test writes the file's
// text and requires the file to be that text
// (PSIBASE_WRITE_INCLUSION_PROOF_VECTORS=1 writes it again).

#include <services/system/BlockProofRow.hpp>
#include <services/system/InclusionProof.hpp>

#include <psibase/blockStore.hpp>

#include <catch2/catch_all.hpp>

#include <chrono>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <iterator>
#include <optional>
#include <sstream>
#include <string>
#include <vector>

using namespace psibase;
using SystemService::checkInclusionProof;
using SystemService::InclusionProof;
using SystemService::inclusionProofBlock;
using SystemService::makeInclusionProof;

namespace
{
   using Bytes = std::vector<unsigned char>;

   std::string hex(std::span<const unsigned char> bytes)
   {
      static const char digits[] = "0123456789abcdef";
      std::string       result;
      for (auto b : bytes)
      {
         result += digits[b >> 4];
         result += digits[b & 15];
      }
      return result;
   }
   std::string hex(std::span<const char> bytes)
   {
      return hex(std::span{reinterpret_cast<const unsigned char*>(bytes.data()), bytes.size()});
   }
   std::string hex(const Checksum256& c)
   {
      return hex(std::span<const unsigned char>{c});
   }
   void put(Bytes& out, std::span<const unsigned char> bytes)
   {
      out.insert(out.end(), bytes.begin(), bytes.end());
   }
   void put32(Bytes& out, std::uint32_t v)
   {
      for (int i = 0; i < 4; ++i)
         out.push_back(static_cast<unsigned char>(v >> (8 * i)));
   }
   Checksum256 hash(const Bytes& b)
   {
      return sha256(b.data(), b.size());
   }
   Checksum256 hashOf(const std::string& text)
   {
      return sha256(text.data(), text.size());
   }

   // The tree of the issue's text over the leaves [a, b), plainly
   Bytes plainTree(const Checksum256&              previous,
                   const std::vector<Checksum256>& leaves,
                   std::uint32_t                   a,
                   std::uint32_t                   b)
   {
      if (b - a == 1)
         return Bytes(leaves[a].begin(), leaves[a].end());
      std::uint32_t k = 1, level = 1;
      while (k * 2 < b - a)
      {
         k *= 2;
         ++level;
      }
      Bytes pre = {0x01};
      put(pre, previous);
      put32(pre, level);
      put32(pre, a >> level);
      put(pre, plainTree(previous, leaves, a, a + k));
      put(pre, plainTree(previous, leaves, a + k, b));
      auto full = hash(pre);
      return Bytes(full.begin(), full.begin() + 16);
   }

   // One step of a fold, as a reader makes it: the node over what it has
   struct FoldStep
   {
      std::uint32_t level;
      std::uint32_t index;
      bool          left;  // what the reader has is the node's left
      Bytes         other;
      Bytes         value;
   };

   // A block of `count` transactions, with or without the two sections,
   // and everything about the transaction at `place`
   struct Case
   {
      std::string   name;
      std::uint32_t count;
      std::uint32_t place;
      bool          sections;

      BlockHeader                    header;
      std::vector<char>              headerBytes;
      Checksum256                    blockId;
      Checksum256                    transactionId;
      std::vector<std::vector<char>> subjective;
      Bytes                          subjectiveList;
      Checksum256                    leaf;
      std::vector<Checksum256>       leaves;
      std::vector<FoldStep>          steps;
      Bytes                          root;
      Checksum256                    proofHash;
      Bytes                          trxPreimage;
      InclusionProof                 expected;
   };

   std::vector<char> transactionOf(std::uint32_t i)
   {
      // (any bytes do: the tree takes a transaction's id, not its form)
      std::string text = "transaction " + std::to_string(i);
      return {text.begin(), text.end()};
   }
   std::vector<std::vector<char>> subjectiveOf(std::uint32_t i)
   {
      // 20 bytes, as a billed transaction has, and for some another item
      std::vector<char> billed(20);
      for (std::size_t j = 0; j < billed.size(); ++j)
         billed[j] = static_cast<char>(i * 7 + j);
      std::vector<std::vector<char>> result = {billed};
      if (i % 3 == 1)
         result.push_back({'x', static_cast<char>(i)});
      return result;
   }

   Case makeCase(std::string name, std::uint32_t count, std::uint32_t place, bool sections)
   {
      Case c{.name = std::move(name), .count = count, .place = place, .sections = sections};
      c.header.previous       = hashOf("the block before " + c.name);
      c.header.blockNum       = 0x01020304 + count;
      c.header.time           = BlockTime{TimePointSec{std::chrono::seconds{1'900'000'000}}};
      c.header.producer       = AccountNumber{"prod"};
      c.header.term           = 7;
      c.header.commitNum      = c.header.blockNum - 2;
      c.header.consensusState = hashOf("consensus");
      c.header.eventMerkleRoot = hashOf("events");
      // (a member after authCode, so that the place of authCode is in
      // the hashed bytes and holds nothing)
      if (count % 2 == 1)
         c.header.previousDelta = StateDeltaRef{hashOf("delta"), 4096};
      c.proofHash = hashOf("proofs of " + c.name);

      for (std::uint32_t i = 0; i < count; ++i)
      {
         const auto trx        = transactionOf(i);
         const auto subjective = subjectiveOf(i);
         Bytes      list;
         put32(list, static_cast<std::uint32_t>(subjective.size()));
         for (const auto& item : subjective)
         {
            put32(list, static_cast<std::uint32_t>(item.size()));
            list.insert(list.end(), item.begin(), item.end());
         }
         Bytes pre = {0x00};
         put(pre, sha256(trx.data(), trx.size()));
         put(pre, hash(list));
         c.leaves.push_back(hash(pre));
         if (i == place)
         {
            c.transactionId  = sha256(trx.data(), trx.size());
            c.subjective     = subjective;
            c.subjectiveList = list;
            c.leaf           = hash(pre);
         }
      }
      if (sections)
      {
         c.leaves.push_back(hash(Bytes{0x02, 'f', 'a', 'i', 'l', 'e', 'd'}));
         c.leaves.push_back(hash(Bytes{0x03, 'c', 'o', 'm', 'm', 'i', 't', 's'}));
      }
      const auto n = static_cast<std::uint32_t>(c.leaves.size());
      c.root        = plainTree(c.header.previous, c.leaves, 0, n);

      // The fold, from the leaf up: walk down to the leaf, then back
      std::vector<FoldStep> down;
      std::uint32_t         a = 0, b = n;
      while (b - a > 1)
      {
         std::uint32_t k = 1, level = 1;
         while (k * 2 < b - a)
         {
            k *= 2;
            ++level;
         }
         const bool left = place < a + k;
         down.push_back({level, a >> level, left,
                         left ? plainTree(c.header.previous, c.leaves, a + k, b)
                              : plainTree(c.header.previous, c.leaves, a, a + k),
                         plainTree(c.header.previous, c.leaves, a, b)});
         if (left)
            b = a + k;
         else
            a += k;
      }
      c.steps.assign(down.rbegin(), down.rend());

      c.trxPreimage = c.root;
      put(c.trxPreimage, c.proofHash);
      c.header.trxHash = hash(c.trxPreimage);
      c.headerBytes    = psio::to_pssz(c.header);
      c.blockId        = BlockInfo{c.header}.blockId;

      c.expected.place      = place;
      c.expected.leaves     = n;
      c.expected.subjective = c.subjective;
      for (const auto& step : c.steps)
         c.expected.siblings.insert(c.expected.siblings.end(), step.other.begin(),
                                    step.other.end());
      c.expected.proofHash = c.proofHash;
      c.expected.header    = c.headerBytes;
      return c;
   }

   std::vector<Case> cases()
   {
      return {
          makeCase("the only transaction of its block", 1, 0, false),
          makeCase("the second of two", 2, 1, false),
          makeCase("the middle of five (an odd number of leaves)", 5, 2, false),
          makeCase("the last of seven", 7, 6, false),
          makeCase("the first of nine (the longest path)", 9, 0, false),
          makeCase("the last of nine (a path of one hash)", 9, 8, false),
          makeCase("the only transaction, with both sections after it", 1, 0, true),
          makeCase("the fourth of six, with both sections after them", 6, 3, true),
      };
   }

   // A record that must not prove its transaction to be in its block
   struct Refused
   {
      std::string    name;
      Checksum256    transactionId;
      Checksum256    blockId;
      InclusionProof proof;
   };
   std::vector<Refused> refusedCases()
   {
      const auto           c = makeCase("the middle of five (an odd number of leaves)", 5, 2, false);
      std::vector<Refused> result;
      auto                 add = [&](std::string name, auto change)
      {
         Refused r{std::move(name), c.transactionId, c.blockId, c.expected};
         change(r);
         result.push_back(std::move(r));
      };
      add("one bit of the path changed", [](Refused& r) { r.proof.siblings[40] ^= 1; });
      add("another place", [](Refused& r) { r.proof.place = 3; });
      add("what it was billed changed", [](Refused& r) { r.proof.subjective[0][0] ^= 1; });
      add("another number of leaves", [](Refused& r) { r.proof.leaves = 6; });
      add("another transaction's id", [](Refused& r) { r.transactionId[31] ^= 1; });
      add("another hash of the proofs", [](Refused& r) { r.proof.proofHash[0] ^= 1; });
      add("one bit of the header changed", [](Refused& r) { r.proof.header[41] ^= 1; });
      add("a byte too few in the path", [](Refused& r) { r.proof.siblings.pop_back(); });
      add("the id of another block", [](Refused& r) { r.blockId[31] ^= 1; });
      return result;
   }

   std::string vectorsText()
   {
      std::ostringstream out;
      auto               str = [](const std::string& s) { return "\"" + s + "\""; };
      out << "{\n";
      out << " \"about\": \"The proof that a transaction is in a block (gofractally/psibase#3278). "
             "Written by libraries/psibase/common/tests/inclusion_proof.cpp, which builds every "
             "value by hand. Hashes and bytes are lower-case hex. `packed` is the PSSZ of the "
             "record { place: u32, leaves: u32, subjective: list of byte lists, siblings: bytes, "
             "proofHash: 32 bytes, header: bytes }. A reader: leaf = SHA-256(00, transactionId, "
             "SHA-256(subjectiveList)); for each step, value = the first 16 bytes of SHA-256(01, "
             "previous, le32(level), le32(index), left, right), where what it has is on `side` and "
             "`other` is the other one; the last value (or the leaf, with no step) is the root; "
             "trxHash = SHA-256(trxPreimage) = SHA-256(root, proofHash) must be the header's; the "
             "block's id is SHA-256(header) with the block's number, high byte first, over its "
             "first four bytes.\",\n";
      out << " \"proves\": [\n";
      const auto all = cases();
      for (std::size_t i = 0; i < all.size(); ++i)
      {
         const auto& c = all[i];
         out << "  {\n";
         out << "   \"name\": " << str(c.name) << ",\n";
         out << "   \"transactionId\": " << str(hex(c.transactionId)) << ",\n";
         out << "   \"blockId\": " << str(hex(c.blockId)) << ",\n";
         out << "   \"packed\": " << str(hex(std::span<const char>{psio::to_pssz(c.expected)}))
             << ",\n";
         out << "   \"place\": " << c.expected.place << ",\n";
         out << "   \"leaves\": " << c.expected.leaves << ",\n";
         out << "   \"subjective\": [";
         for (std::size_t j = 0; j < c.subjective.size(); ++j)
            out << (j ? ", " : "") << str(hex(std::span<const char>{c.subjective[j]}));
         out << "],\n";
         out << "   \"siblings\": " << str(hex(std::span<const char>{c.expected.siblings})) << ",\n";
         out << "   \"proofHash\": " << str(hex(c.proofHash)) << ",\n";
         out << "   \"header\": " << str(hex(std::span<const char>{c.headerBytes})) << ",\n";
         out << "   \"headerPrevious\": " << str(hex(c.header.previous)) << ",\n";
         out << "   \"headerBlockNum\": " << c.header.blockNum << ",\n";
         out << "   \"headerTrxHash\": " << str(hex(c.header.trxHash)) << ",\n";
         out << "   \"subjectiveList\": " << str(hex(std::span<const unsigned char>{c.subjectiveList}))
             << ",\n";
         out << "   \"subjectiveHash\": " << str(hex(hash(c.subjectiveList))) << ",\n";
         out << "   \"leaf\": " << str(hex(c.leaf)) << ",\n";
         out << "   \"steps\": [";
         for (std::size_t j = 0; j < c.steps.size(); ++j)
         {
            const auto& s = c.steps[j];
            out << (j ? ",\n             " : "") << "{\"level\": " << s.level
                << ", \"index\": " << s.index << ", \"side\": "
                << str(s.left ? "left" : "right") << ", \"other\": "
                << str(hex(std::span<const unsigned char>{s.other})) << ", \"value\": "
                << str(hex(std::span<const unsigned char>{s.value})) << "}";
         }
         out << "],\n";
         out << "   \"root\": " << str(hex(std::span<const unsigned char>{c.root})) << ",\n";
         out << "   \"trxPreimage\": " << str(hex(std::span<const unsigned char>{c.trxPreimage}))
             << "\n";
         out << "  }" << (i + 1 < all.size() ? "," : "") << "\n";
      }
      out << " ],\n";
      out << " \"refused\": [\n";
      const auto refused = refusedCases();
      for (std::size_t i = 0; i < refused.size(); ++i)
      {
         const auto& r = refused[i];
         out << "  {\"name\": " << str(r.name) << ",\n   \"transactionId\": "
             << str(hex(r.transactionId)) << ",\n   \"blockId\": " << str(hex(r.blockId))
             << ",\n   \"packed\": " << str(hex(std::span<const char>{psio::to_pssz(r.proof)}))
             << "}" << (i + 1 < refused.size() ? "," : "") << "\n";
      }
      out << " ]\n}\n";
      return out.str();
   }
}  // namespace

TEST_CASE("A proof made from a block's tree is the record built by hand, and proves its block",
          "[inclusion-proof]")
{
   for (const auto& c : cases())
   {
      INFO(c.name);
      const TransactionTreeLevels tree(c.header.previous, c.leaves);
      const auto proof = makeInclusionProof(tree, c.place, c.subjective, c.proofHash, c.headerBytes);
      CHECK(proof == c.expected);
      // The bytes of the header are the bytes the block's id is the hash
      // of: no code of auth services, and a header a reader can unpack
      CHECK(headerWithoutAuthCode(c.headerBytes) == c.headerBytes);
      CHECK(psio::from_pssz<BlockHeader>(c.expected.header).trxHash == c.header.trxHash);

      const auto shown = inclusionProofBlock(c.transactionId, c.expected);
      REQUIRE(shown.has_value());
      CHECK(*shown == c.blockId);
      CHECK(checkInclusionProof(c.transactionId, c.expected, c.blockId));
      // The record packed and read again is the record
      const auto packed = psio::to_pssz(c.expected);
      CHECK(psio::from_pssz<InclusionProof>(packed) == c.expected);

      // The steps of the fold are the issue's nodes: the last is the root
      if (c.steps.empty())
         CHECK(c.root == Bytes(c.leaf.begin(), c.leaf.end()));
      else
         CHECK(c.steps.back().value == c.root);
      CHECK(c.trxPreimage.size() == (c.expected.leaves == 1 ? 64u : 48u));
   }
}

TEST_CASE("A record that is changed anywhere proves nothing", "[inclusion-proof]")
{
   for (const auto& r : refusedCases())
   {
      INFO(r.name);
      CHECK(!checkInclusionProof(r.transactionId, r.proof, r.blockId));
   }
   // One bit of each byte of each member, on the longest path
   const auto c = makeCase("the first of nine (the longest path)", 9, 0, false);
   REQUIRE(checkInclusionProof(c.transactionId, c.expected, c.blockId));
   for (std::size_t i = 0; i < c.expected.siblings.size(); ++i)
   {
      auto changed = c.expected;
      changed.siblings[i] ^= 0x10;
      CHECK(!checkInclusionProof(c.transactionId, changed, c.blockId));
   }
   for (std::size_t i = 0; i < c.expected.header.size(); ++i)
   {
      auto changed = c.expected;
      changed.header[i] ^= 0x10;
      CHECK(!checkInclusionProof(c.transactionId, changed, c.blockId));
   }
   for (std::size_t i = 0; i < 32; ++i)
   {
      auto changed = c.expected;
      changed.proofHash[i] ^= 0x10;
      CHECK(!checkInclusionProof(c.transactionId, changed, c.blockId));
      auto id = c.transactionId;
      id[i] ^= 0x10;
      CHECK(!checkInclusionProof(id, c.expected, c.blockId));
   }
   for (std::size_t item = 0; item < c.expected.subjective.size(); ++item)
      for (std::size_t i = 0; i < c.expected.subjective[item].size(); ++i)
      {
         auto changed = c.expected;
         changed.subjective[item][i] ^= 0x10;
         CHECK(!checkInclusionProof(c.transactionId, changed, c.blockId));
      }
   // An item more, an item fewer
   {
      auto changed = c.expected;
      changed.subjective.push_back({});
      CHECK(!checkInclusionProof(c.transactionId, changed, c.blockId));
      changed = c.expected;
      changed.subjective.clear();
      CHECK(!checkInclusionProof(c.transactionId, changed, c.blockId));
   }
   // Every other place, every other number of leaves
   for (std::uint32_t place = 0; place < 12; ++place)
      for (std::uint32_t leaves = 0; leaves < 12; ++leaves)
         if (place != c.expected.place || leaves != c.expected.leaves)
         {
            auto changed   = c.expected;
            changed.place  = place;
            changed.leaves = leaves;
            INFO(place << " of " << leaves);
            CHECK(!checkInclusionProof(c.transactionId, changed, c.blockId));
         }
   // A header with the code of auth services is a header, and is not
   // the bytes a block's id is the hash of
   {
      auto with = c.header;
      with.authCode.emplace();
      auto changed   = c.expected;
      changed.header = psio::to_pssz(with);
      CHECK(BlockInfo{with}.blockId == c.blockId);
      CHECK(!inclusionProofBlock(c.transactionId, changed));
   }
   // A header a reader that skips would take: two places more at the
   // end of its fixed part, which hold nothing (the form
   // fivePlacesFourthAndFifthEmpty of block-header-v2.json, made here).
   // Not the bytes a header is packed to, so not a header here (the rule
   // of psibase/exactPssz.hpp); refused before its hash is asked.
   {
      REQUIRE(c.header.previousDelta);
      auto          changed = c.expected;
      auto&         h       = changed.header;
      std::uint32_t fixed;
      std::memcpy(&fixed, h.data(), 4);
      REQUIRE(fixed == 152 + 12);
      for (std::size_t at : {0u, 4u + 152u, 4u + 156u, 4u + 160u})
      {
         std::uint32_t v;
         std::memcpy(&v, h.data() + at, 4);
         v += 8;
         std::memcpy(h.data() + at, &v, 4);
      }
      const auto    end = static_cast<std::uint32_t>(h.size() + 8 - 4);
      const char*   e   = reinterpret_cast<const char*>(&end);
      h.insert(h.begin() + 4 + fixed, e, e + 4);
      h.insert(h.begin() + 4 + fixed, e, e + 4);
      REQUIRE(psio::validate_pssz<BlockHeader>(std::span<const char>{h}).ok());
      CHECK(psio::to_pssz(psio::from_pssz<BlockHeader>(std::span<const char>{h})) ==
            c.headerBytes);
      CHECK(!inclusionProofBlock(c.transactionId, changed));
   }
   // Bytes that are no header at all
   {
      auto changed = c.expected;
      changed.header.resize(40);
      CHECK(!inclusionProofBlock(c.transactionId, changed));
      changed.header.clear();
      CHECK(!inclusionProofBlock(c.transactionId, changed));
      changed = c.expected;
      changed.header.push_back(0);
      CHECK(!inclusionProofBlock(c.transactionId, changed));
   }
}

namespace
{
   // A block as a node holds it: packed transactions with senders, their
   // subjective data, and the header over the tree of the issue's text
   // (plainTree above), set here by hand
   Block blockOf(std::uint32_t count, bool sections, bool authCode)
   {
      Block block;
      block.header.previous = hashOf("before a block of " + std::to_string(count));
      block.header.blockNum = 700 + count;
      block.header.producer = AccountNumber{"prod"};
      if (authCode)
         block.header.authCode.emplace().push_back(BlockHeaderCode{.code = {'c', 'o', 'd', 'e'}});
      if (count % 2 == 0)
         block.header.previousDelta = StateDeltaRef{hashOf("delta"), 77};
      block.proofHash = hashOf("signatures");
      std::vector<Checksum256> leaves;
      for (std::uint32_t i = 0; i < count; ++i)
      {
         Transaction trx;
         trx.tapos.refBlockIndex = static_cast<std::uint8_t>(i);
         trx.actions.push_back(Action{.sender  = AccountNumber{i % 2 ? "bob" : "alice"},
                                      .service = AccountNumber{"tokens"},
                                      .rawData = {static_cast<char>(i)}});
         if (i == 2)
            trx.actions.push_back(Action{.sender = AccountNumber{"carol"}});
         block.transactions.push_back(psio::shared_pssz<Transaction>{trx});
         block.subjectiveData.push_back(subjectiveOf(i));

         const auto& packed = block.transactions.back();
         Bytes       list;
         put32(list, static_cast<std::uint32_t>(block.subjectiveData[i].size()));
         for (const auto& item : block.subjectiveData[i])
         {
            put32(list, static_cast<std::uint32_t>(item.size()));
            list.insert(list.end(), item.begin(), item.end());
         }
         Bytes pre = {0x00};
         put(pre, sha256(packed.data(), packed.size()));
         put(pre, hash(list));
         leaves.push_back(hash(pre));
      }
      if (sections)
      {
         block.failedEvents = std::vector<char>{'f', 'a', 'i', 'l', 'e', 'd'};
         block.deltaCommits.emplace().emplace_back();
         Bytes failed = {0x02};
         failed.insert(failed.end(), block.failedEvents->begin(), block.failedEvents->end());
         leaves.push_back(hash(failed));
         Bytes      commits = {0x03};
         const auto packed  = psio::to_pssz(*block.deltaCommits);
         commits.insert(commits.end(), packed.begin(), packed.end());
         leaves.push_back(hash(commits));
      }
      Bytes pre;
      if (!leaves.empty())
         pre = plainTree(block.header.previous, leaves, 0, static_cast<std::uint32_t>(leaves.size()));
      put(pre, block.proofHash);
      block.header.trxHash = hash(pre);
      return block;
   }

   // BlockProofs of a block's parts as bytes: the two lists copied, the
   // two sections as their leaves
   std::optional<SystemService::BlockProofs> madeOf(std::span<const char>                h,
                                                    const Checksum256&                   proofHash,
                                                    std::span<const char>                t,
                                                    std::span<const char>                s,
                                                    std::optional<std::span<const char>> f,
                                                    std::optional<std::span<const char>> c)
   {
      return SystemService::BlockProofs::make(
          h, proofHash, {t.begin(), t.end()}, {s.begin(), s.end()},
          f ? std::optional{failedEventsLeaf(*f)} : std::nullopt,
          c ? std::optional{deltaCommitsLeaf(*c)} : std::nullopt);
   }

   std::optional<SystemService::BlockProofs> proofsOf(const Block& block)
   {
      std::optional<std::vector<char>>     commits;
      std::optional<std::span<const char>> failedSpan, commitsSpan;
      if (block.failedEvents)
         failedSpan = *block.failedEvents;
      if (block.deltaCommits)
      {
         commits     = psio::to_pssz(*block.deltaCommits);
         commitsSpan = *commits;
      }
      return madeOf(psio::to_pssz(block.header), block.proofHash,
                    psio::to_pssz(block.transactions), psio::to_pssz(block.subjectiveData),
                    failedSpan, commitsSpan);
   }
}  // namespace

TEST_CASE("From a block's parts, made once: the proof of each of its transactions",
          "[inclusion-proof]")
{
   for (std::uint32_t count : {1u, 2u, 3u, 5u, 9u, 64u, 65u})
      for (int shape = 0; shape < 4; ++shape)
      {
         INFO(count << " transactions, shape " << shape);
         const auto block   = blockOf(count, shape & 1, shape & 2);
         const auto blockId = BlockInfo{block.header}.blockId;
         const auto proofs  = proofsOf(block);
         REQUIRE(proofs.has_value());
         CHECK(proofs->blockId() == blockId);
         for (std::uint32_t i = 0; i < count; ++i)
         {
            const auto& trx = block.transactions[i];
            const auto  id  = sha256(trx.data(), trx.size());
            const auto  at  = proofs->placeOf(id);
            REQUIRE(at.has_value());
            CHECK(*at == i);
            const auto proof = proofs->proof(i);
            CHECK(proof.place == i);
            CHECK(proof.leaves == count + (shape & 1 ? 2 : 0));
            CHECK(proof.subjective == block.subjectiveData[i]);
            CHECK(proof.proofHash == block.proofHash);
            // The header without the code of auth services, whatever the
            // block's row has
            auto bare = block.header;
            bare.authCode.reset();
            CHECK(proof.header == psio::to_pssz(bare));
            CHECK(checkInclusionProof(id, proof, blockId));
            // Who it was sent as: the senders of its actions and no other
            CHECK(proofs->sentAs(i, AccountNumber{i % 2 ? "bob" : "alice"}));
            CHECK(!proofs->sentAs(i, AccountNumber{i % 2 ? "alice" : "bob"}));
            CHECK(proofs->sentAs(i, AccountNumber{"carol"}) == (i == 2));
            CHECK(!proofs->sentAs(i, AccountNumber{"tokens"}));
         }
         // A transaction that is not in it has no place
         CHECK(!proofs->placeOf(hashOf("another transaction")));
         CHECK(!proofs->placeOf(Checksum256{}));
      }
   // A block of no transaction has no proof to give, and is a block
   {
      const auto proofs = proofsOf(blockOf(0, false, false));
      REQUIRE(proofs.has_value());
      CHECK(!proofs->placeOf(Checksum256{}));
   }
}

TEST_CASE("Parts that are not a block's give no proof, and nothing aborts", "[inclusion-proof]")
{
   const auto block = blockOf(5, true, false);
   REQUIRE(proofsOf(block).has_value());
   const auto header       = psio::to_pssz(block.header);
   const auto transactions = psio::to_pssz(block.transactions);
   const auto subjective   = psio::to_pssz(block.subjectiveData);
   const auto commits      = psio::to_pssz(*block.deltaCommits);
   using SystemService::BlockProofs;
   auto make = [&](std::span<const char> h, std::span<const char> t, std::span<const char> s,
                   std::optional<std::span<const char>> f, std::optional<std::span<const char>> c,
                   Checksum256 proofHash)
   { return madeOf(h, proofHash, t, s, f, c).has_value(); };
   const std::span<const char> failed{*block.failedEvents};
   REQUIRE(make(header, transactions, subjective, failed, commits, block.proofHash));
   // Not under the header's trxHash: a section missing, another hash of
   // the signatures, the lists of another block
   CHECK(!make(header, transactions, subjective, failed, std::nullopt, block.proofHash));
   CHECK(!make(header, transactions, subjective, std::nullopt, commits, block.proofHash));
   CHECK(!make(header, transactions, subjective, failed, commits, hashOf("other signatures")));
   {
      const auto other = blockOf(3, false, false);
      CHECK(!make(header, psio::to_pssz(other.transactions), psio::to_pssz(other.subjectiveData),
                  failed, commits, block.proofHash));
      // (lists of two lengths)
      CHECK(!make(header, transactions, psio::to_pssz(other.subjectiveData), failed, commits,
                  block.proofHash));
   }
   // One bit of any part, anywhere: nothing, or (where the bit is one no
   // hash covers and no reader minds) never a proof of other bytes
   auto everyBit = [&](const std::vector<char>& part, auto with)
   {
      int taken = 0;
      for (std::size_t i = 0; i < part.size(); ++i)
      {
         auto changed = part;
         changed[i] ^= 0x04;
         if (with(changed))
            ++taken;
      }
      return taken;
   };
   // (a header changed where neither `previous` nor `trxHash` is, is the
   // header of another block over the same tree: its id is another)
   const auto blockId = BlockInfo{block.header}.blockId;
   CHECK(everyBit(header,
                  [&](const auto& h)
                  {
                     auto made =
                         madeOf(h, block.proofHash, transactions, subjective, failed, commits);
                     return made && made->blockId() == blockId;
                  }) == 0);
   CHECK(everyBit(transactions, [&](const auto& t)
                  { return make(header, t, subjective, failed, commits, block.proofHash); }) == 0);
   CHECK(everyBit(subjective, [&](const auto& s)
                  { return make(header, transactions, s, failed, commits, block.proofHash); }) == 0);
   CHECK(everyBit(commits, [&](const auto& c)
                  { return make(header, transactions, subjective, failed, c, block.proofHash); }) == 0);
   // Cut short anywhere, and no bytes at all
   for (std::size_t n = 0; n < transactions.size(); ++n)
      CHECK(!make(header, std::span{transactions}.first(n), subjective, failed, commits,
                  block.proofHash));
   for (std::size_t n = 0; n < subjective.size(); ++n)
      CHECK(!make(header, transactions, std::span{subjective}.first(n), failed, commits,
                  block.proofHash));
   for (std::size_t n = 0; n < header.size(); ++n)
      CHECK(!make(std::span{header}.first(n), transactions, subjective, failed, commits,
                  block.proofHash));
}

namespace
{
   // A row in memory, read as the node's block log is read: by offset.
   // It counts the bytes it hands out.
   struct RowReader
   {
      const std::vector<char>* row;
      std::size_t              bytes = 0;
      std::uint32_t operator()(std::uint32_t offset, std::span<char> dest)
      {
         if (!row)
            return SystemService::noBlockLogRow;
         if (offset < row->size())
         {
            const auto n = std::min<std::size_t>(dest.size(), row->size() - offset);
            std::memcpy(dest.data(), row->data() + offset, n);
            bytes += n;
         }
         return static_cast<std::uint32_t>(row->size());
      }
   };
}  // namespace

TEST_CASE("From a block's row of the block log: its proofs, the signatures never read",
          "[inclusion-proof]")
{
   using SystemService::blockLogRowHeader;
   using SystemService::blockLogRowProofs;
   for (std::uint32_t count : {1u, 2u, 3u, 5u, 9u, 200u})
      for (int shape = 0; shape < 8; ++shape)
      {
         auto block = blockOf(count, shape & 1, shape & 2);
         if (shape & 4)
         {
            // The signatures: more bytes than the rest of the block
            block.proofs.emplace();
            for (std::uint32_t i = 0; i < count; ++i)
               block.proofs->push_back({std::vector<char>(1500, static_cast<char>(i))});
         }
         const auto blockId = BlockInfo{block.header}.blockId;
         // As this library stores it (parts deflated where that is
         // shorter), at the strongest level, and with every part as it is
         for (int form = 0; form < 3; ++form)
         {
            INFO(count << " transactions, shape " << shape << ", form " << form);
            const auto row = form == 0   ? toStored(block)
                             : form == 1 ? toStored(block, 9)
                                         : toStored(block, std::nullopt);
            if (count == 200 && form < 2)
               REQUIRE(storedParts(row)[0].kind == storedPartDeflate);
            if (form == 2)
               REQUIRE(storedParts(row)[0].kind == storedPartPlain);
            RowReader  reader{&row};
            const auto proofs = blockLogRowProofs(reader);
            REQUIRE(proofs.has_value());
            CHECK(proofs->blockId() == blockId);
            if (shape & 4)
            {
               // (1500 bytes of signature a transaction, none of them read)
               CHECK(reader.bytes + 1500 * count <= row.size());
            }
            for (std::uint32_t i = 0; i < count; ++i)
            {
               const auto& trx = block.transactions[i];
               const auto  id  = sha256(trx.data(), trx.size());
               REQUIRE(proofs->placeOf(id) == i);
               CHECK(checkInclusionProof(id, proofs->proof(i), blockId));
            }
            // The header alone: the row's own bytes of it, and little read
            RowReader  headerReader{&row};
            const auto header = blockLogRowHeader(headerReader);
            REQUIRE(header.has_value());
            CHECK(*header == psio::to_pssz(block.header));
            CHECK(headerReader.bytes == 5 + header->size());
            RowReader held{&row};
            CHECK(SystemService::blockLogRowHeld(held));
         }
      }
   // No row
   {
      RowReader reader{nullptr};
      CHECK(!blockLogRowProofs(reader).has_value());
      CHECK(!blockLogRowHeader(reader).has_value());
      CHECK(!SystemService::blockLogRowHeld(reader));
   }
}

TEST_CASE("A row that is not a stored block gives no proof, and nothing aborts",
          "[inclusion-proof]")
{
   using SystemService::blockLogRowProofs;
   auto block = blockOf(9, true, false);
   block.proofs.emplace();
   for (std::uint32_t i = 0; i < 9; ++i)
      block.proofs->push_back({std::vector<char>(40, static_cast<char>(i))});
   const auto blockId = BlockInfo{block.header}.blockId;
   for (int form = 0; form < 2; ++form)
   {
      const auto row   = form == 0 ? toStored(block, 9) : toStored(block, std::nullopt);
      const auto parts = storedParts(row);
      // (the test's own knowledge of where the signatures lie: after the
      // header, the hash and the two parts before them)
      RowReader  whole{&row};
      const auto unchanged = blockLogRowProofs(whole);
      REQUIRE(unchanged.has_value());
      // Cut short anywhere: nothing
      for (std::size_t n = 0; n < row.size(); ++n)
      {
         const std::vector<char> cut(row.begin(), row.begin() + n);
         RowReader               reader{&cut};
         INFO("form " << form << ", the first " << n << " bytes");
         CHECK(!blockLogRowProofs(reader).has_value());
      }
      // Bytes after its end: nothing
      {
         auto longer = row;
         longer.push_back(0);
         RowReader reader{&longer};
         CHECK(!blockLogRowProofs(reader).has_value());
      }
      // One bit of any byte: nothing, or the proofs of this very block
      // (a bit inside the signatures, which no proof reads) or of the
      // block with another header over the same tree, whose id is another
      std::size_t same = 0, other = 0;
      for (std::size_t i = 0; i < row.size(); ++i)
      {
         auto changed = row;
         changed[i] ^= 0x20;
         RowReader  reader{&changed};
         const auto proofs = blockLogRowProofs(reader);
         if (!proofs)
            continue;
         if (proofs->blockId() == blockId)
            ++same;
         else
            ++other;
         for (std::uint32_t t = 0; t < 9; ++t)
         {
            const auto& trx = block.transactions[t];
            const auto  id  = sha256(trx.data(), trx.size());
            REQUIRE(proofs->placeOf(id) == t);
            // What it gives is a proof of the block it names, and of
            // this block the proof the unchanged row gives
            CHECK(checkInclusionProof(id, proofs->proof(t), proofs->blockId()));
            if (proofs->blockId() == blockId)
               CHECK(proofs->proof(t) == unchanged->proof(t));
         }
      }
      // (the bytes inside the signatures leave the block's own proofs
      // standing: 9 signatures of 40 bytes. With every part as it is, no
      // byte outside the signatures part does; a deflated part may have a
      // bit that changes nothing of what it inflates to.)
      INFO("form " << form << ": " << same << " leave the block's proofs, " << other
                   << " give another block's");
      CHECK(same >= 9 * 40);
      if (form == 1)
         CHECK(same <= parts[2].size);
      // A part said to be longer than the limit is not read at all
      {
         // 01, le32(header), header, 32 of hash, then the transactions'
         // kind and its length
         const std::size_t at = 5 + psio::to_pssz(block.header).size() + 32 + 1;
         auto              changed = row;
         const std::uint32_t big   = SystemService::maxProofRowPart + 1;
         std::memcpy(changed.data() + at, &big, 4);
         RowReader reader{&changed};
         bool      over = false;
         CHECK(!blockLogRowProofs(reader, &over).has_value());
         CHECK(over);
         CHECK(reader.bytes < 5 + psio::to_pssz(block.header).size() + 32 + 16);
         // (and a row that is refused for anything else is not "over")
         auto      cut = row;
         cut.resize(row.size() - 1);
         RowReader cutReader{&cut};
         over = true;
         CHECK(!blockLogRowProofs(cutReader, &over).has_value());
         CHECK(!over);
         RowReader wholeReader{&row};
         over = true;
         CHECK(blockLogRowProofs(wholeReader, &over).has_value());
         CHECK(!over);
      }
   }
}

TEST_CASE("The vector file of inclusion proofs is what this test writes", "[inclusion-proof]")
{
   const std::string path = PSIBASE_INCLUSION_PROOF_VECTORS;
   const auto        text = vectorsText();
   if (std::getenv("PSIBASE_WRITE_INCLUSION_PROOF_VECTORS"))
   {
      std::ofstream out(path, std::ios::binary);
      out << text;
   }
   std::ifstream in(path, std::ios::binary);
   REQUIRE(in.good());
   const std::string file{std::istreambuf_iterator<char>(in), {}};
   CHECK(file == text);
}
