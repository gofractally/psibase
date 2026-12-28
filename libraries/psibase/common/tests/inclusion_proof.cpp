// The proof that a transaction is in a block (gofractally/psibase#3278,
// packages/system/Transact/include/services/system/InclusionProof.hpp):
// the record, the one function that makes it and the one that checks it,
// on blocks put together here by hand. What is expected is built here
// from the issue's text: the leaves, the nodes and each step of the fold
// are hashed in this file, the block's id is the node's own
// (psibase::BlockInfo).
//
// The cases are also doc/consensus/vectors/inclusion-proof.json, which the
// readers in every language are held to. The file is made by
// rust/psibase/tests/inclusion_proof_vectors.rs, and this test READS it
// and writes nothing: what is built here must be the file's text, case
// for case, and every refused case of the file must be refused here (the
// last two tests; the last says which file that is in each build).
//
// Built for wasm too (psibase-common-tests under the build's tester). There
// a refusal ends the program instead of throwing, so the lines that expect
// one are the native build's alone (#ifndef COMPILING_WASM).

#include <services/system/BlockProofRow.hpp>
#include <services/system/InclusionProof.hpp>

#include <psibase/blockStore.hpp>

#include <catch2/catch_all.hpp>
#include <rapidjson/document.h>

#include <algorithm>
#include <chrono>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <iterator>
#include <optional>
#include <sstream>
#include <string>
#include <string_view>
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

   // The optional members a header can have. authCode is never in the
   // bytes that are hashed, so never in a proof's header. deploymentRoot
   // is in every header (a block without it is no block), so it is no
   // shape of its own: makeCase sets it in all of them.
   enum class Header
   {
      plain,      // previousDelta where the count is odd, as the first cases
      producers,  // newConsensus: producers of the CFT kind, one with a finality key
      bft,        // newConsensus: the BFT alternative
      aggregate,  // newConsensus with aggregateFinality
      deltaSet,   // deltaSet alone
      deltas,     // previousDelta and deltaSet
      all,        // newConsensus, previousDelta and deltaSet
   };

   // The hash of the code that checks a producer's signature, and of the
   // code that checks its finality key. A claim names its code by the 32
   // bytes of the code's hash, and the record lists both: `services` has
   // the code of each kind of key, a producer's `auth` names the first,
   // and its `finality` and the record's `aggregateFinality` name the
   // second. (As the file's maker builds the record.)
   Checksum256 signatureCode()
   {
      return hashOf("code");
   }
   Checksum256 finalityCode()
   {
      return hashOf("finality code");
   }

   Consensus consensusOf(Header shape)
   {
      Consensus             result;
      std::vector<Producer> producers = {
          Producer{AccountNumber{"alice"}, Claim{signatureCode(), {1, 2, 3}}, {}},
          Producer{AccountNumber{"bob"}, Claim{signatureCode(), {4, 5}},
                   Claim{finalityCode(), {6, 7, 8, 9}}}};
      if (shape == Header::bft)
         result.data = BftConsensus{producers};
      else
         result.data = CftConsensus{producers};
      result.services = {
          BlockHeaderAuthAccount{AccountNumber{"verify-sig"}, signatureCode(), 0, 0},
          BlockHeaderAuthAccount{AccountNumber{"verify-bls"}, finalityCode(), 0, 0}};
      // (in the order of the accounts' numbers, as a record lists them)
      std::sort(result.services.begin(), result.services.end(),
                [](const BlockHeaderAuthAccount& a, const BlockHeaderAuthAccount& b)
                { return a.codeNum.value < b.codeNum.value; });
      if (shape == Header::aggregate || shape == Header::all)
         result.aggregateFinality = finalityCode();
      return result;
   }

   Case makeCase(std::string   name,
                 std::uint32_t count,
                 std::uint32_t place,
                 bool          sections,
                 Header        shape = Header::plain)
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
      if (shape == Header::plain ? count % 2 == 1 : (shape == Header::deltas || shape == Header::all))
         c.header.previousDelta = StateDeltaRef{hashOf("delta"), 4096};
      if (shape == Header::deltaSet || shape == Header::deltas || shape == Header::all)
         c.header.deltaSet = DeltaSetRef{c.header.blockNum - 3, hashOf("delta set")};
      if (shape == Header::producers || shape == Header::bft || shape == Header::aggregate ||
          shape == Header::all)
         c.header.newConsensus = consensusOf(shape);
      // Every block's header has the root of the deployment tree. Here it
      // is the hash of a text and the root of no tree: a proof says which
      // block a transaction is in, and its reader checks the root against
      // nothing (it is 32 of the bytes the block's id is the hash of).
      c.header.deploymentRoot = hashOf("deployment root");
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
          // larger trees: an index above 0 above the second level
          makeCase("place 37 of 40", 40, 37, false),
          makeCase("place 20 of 33 (just past a power of two)", 33, 20, false),
          makeCase("the last of 33 (a path of one hash)", 33, 32, false),
          makeCase("the first of 33 (the longest path)", 33, 0, false),
          // every optional member a hashed header can have
          makeCase("header with new producers, one with a finality key", 3, 1, false,
                   Header::producers),
          makeCase("header with new producers of the BFT kind", 3, 2, false, Header::bft),
          makeCase("header with new producers and aggregateFinality", 4, 0, false,
                   Header::aggregate),
          makeCase("header with deltaSet alone", 4, 3, false, Header::deltaSet),
          makeCase("header with previousDelta and deltaSet", 2, 0, false, Header::deltas),
          makeCase("header with newConsensus, previousDelta and deltaSet", 5, 4, true,
                   Header::all),
      };
   }

   // The record's packing, written out. The fixed part is 52 bytes:
   // place, leaves, where the subjective data begins, where the path
   // begins, proofHash, where the header begins (each "where" counted
   // from the record's first byte). Then the three in that order, with
   // nothing between them. No length leads the record: it is declared
   // never to change. A list of byte lists is, for each item, le32 of
   // where it begins (counted from the list's first byte), then the items.
   constexpr std::uint32_t recordFixed = 52;
   Bytes listByHand(const std::vector<std::vector<char>>& items)
   {
      Bytes         out;
      std::uint32_t at = 4 * static_cast<std::uint32_t>(items.size());
      for (const auto& item : items)
      {
         put32(out, at);
         at += static_cast<std::uint32_t>(item.size());
      }
      for (const auto& item : items)
         out.insert(out.end(), item.begin(), item.end());
      return out;
   }
   std::vector<char> packedByHand(const InclusionProof& proof)
   {
      const auto list = listByHand(proof.subjective);
      Bytes      out;
      put32(out, proof.place);
      put32(out, proof.leaves);
      put32(out, recordFixed);
      put32(out, recordFixed + static_cast<std::uint32_t>(list.size()));
      put(out, proof.proofHash);
      put32(out, recordFixed + static_cast<std::uint32_t>(list.size() + proof.siblings.size()));
      out.insert(out.end(), list.begin(), list.end());
      out.insert(out.end(), proof.siblings.begin(), proof.siblings.end());
      out.insert(out.end(), proof.header.begin(), proof.header.end());
      return {out.begin(), out.end()};
   }
   void set32(std::vector<char>& bytes, std::size_t at, std::uint32_t v)
   {
      for (int i = 0; i < 4; ++i)
         bytes[at + i] = static_cast<char>(v >> (8 * i));
   }
   std::uint32_t get32(const std::vector<char>& bytes, std::size_t at)
   {
      std::uint32_t v = 0;
      for (int i = 0; i < 4; ++i)
         v |= std::uint32_t{static_cast<unsigned char>(bytes[at + i])} << (8 * i);
      return v;
   }

   // Bytes that must not prove the transaction to be in the block
   struct Refused
   {
      std::string       name;
      Checksum256       transactionId;
      Checksum256       blockId;
      InclusionProof    proof;
      std::vector<char> packed;
   };
   std::vector<Refused> refusedCases()
   {
      const auto           c = makeCase("the middle of five (an odd number of leaves)", 5, 2, false);
      std::vector<Refused> result;
      auto                 add = [&](std::string name, auto change)
      {
         Refused r{std::move(name), c.transactionId, c.blockId, c.expected, {}};
         change(r);
         r.packed = packedByHand(r.proof);
         result.push_back(std::move(r));
      };
      // The record's own bytes, changed after they were packed
      auto addBytes = [&](std::string name, auto change)
      {
         Refused r{std::move(name), c.transactionId, c.blockId, c.expected,
                   packedByHand(c.expected)};
         change(r.packed);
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
      // The header is the hashed one: with the code of auth services,
      // even an empty list of it, it is another byte string
      add("a header that has authCode, an empty list",
          [&](Refused& r)
          {
             auto with = c.header;
             with.authCode.emplace();
             r.proof.header = psio::to_pssz(with);
          });

      // Not exactly the record's packing
      const std::uint32_t listBytes = get32(packedByHand(c.expected), 12) - recordFixed;
      addBytes("the older form: a length before the record",
               [](std::vector<char>& b)
               {
                  const char lead[4] = {static_cast<char>(recordFixed), 0, 0, 0};
                  b.insert(b.begin(), lead, lead + 4);
               });
      addBytes("a byte between the fixed part and the first member",
               [](std::vector<char>& b)
               {
                  for (std::size_t at : {8u, 12u, 48u})
                     set32(b, at, get32(b, at) + 1);
                  b.insert(b.begin() + recordFixed, '\0');
               });
      addBytes("the path before the subjective data: offsets out of order",
               [&](std::vector<char>& b)
               {
                  const auto        path = get32(b, 48) - get32(b, 12);
                  std::vector<char> list(b.begin() + recordFixed, b.begin() + recordFixed + listBytes);
                  b.erase(b.begin() + recordFixed, b.begin() + recordFixed + listBytes);
                  b.insert(b.begin() + recordFixed + path, list.begin(), list.end());
                  set32(b, 12, recordFixed);
                  set32(b, 8, recordFixed + path);
               });
      addBytes("the header said to begin past the end",
               [](std::vector<char>& b) { set32(b, 48, static_cast<std::uint32_t>(b.size()) + 1); });
      addBytes("the subjective data's list with a byte between its offsets and its items",
               [&](std::vector<char>& b)
               {
                  const auto items = get32(b, recordFixed) / 4;
                  for (std::uint32_t i = 0; i < items; ++i)
                     set32(b, recordFixed + 4 * i, get32(b, recordFixed + 4 * i) + 1);
                  b.insert(b.begin() + recordFixed + 4 * items, '\0');
                  for (std::size_t at : {12u, 48u})
                     set32(b, at, get32(b, at) + 1);
               });
      addBytes("a byte after the record, which is one more byte of the header",
               [](std::vector<char>& b) { b.push_back('\0'); });
      addBytes("cut one byte short", [](std::vector<char>& b) { b.pop_back(); });
      addBytes("the fixed part alone", [](std::vector<char>& b) { b.resize(recordFixed); });
      addBytes("no bytes", [](std::vector<char>& b) { b.clear(); });
      return result;
   }

   // The file's text from the line `"proves": [` to the end of the
   // nineteenth refused case: everything of the file that is built here.
   // Before it the file has its first line and the line `about`, which is
   // its maker's; after it one refused case more, which only its maker
   // builds (a header no packer of this library writes), and the two
   // lines that close the file.
   std::string builtText()
   {
      std::ostringstream out;
      auto               str = [](const std::string& s) { return "\"" + s + "\""; };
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
             << ",\n   \"packed\": " << str(hex(std::span<const char>{r.packed})) << "},\n";
      }
      return out.str();
   }

   const char* const theLongerClaimIsOf = "header with new producers, one with a finality key";

   rapidjson::Document loadVectors()
   {
      std::ifstream in(PSIBASE_INCLUSION_PROOF_VECTORS, std::ios::binary);
      REQUIRE(in.good());
      const std::string   text{std::istreambuf_iterator<char>(in), {}};
      rapidjson::Document doc;
      doc.Parse(text.data(), text.size());
      REQUIRE(!doc.HasParseError());
      return doc;
   }
   std::vector<char> unhex(const rapidjson::Value& v)
   {
      const std::string_view text{v.GetString(), v.GetStringLength()};
      auto                   nibble = [](char ch) -> unsigned
      { return ch <= '9' ? ch - '0' : (ch | 0x20) - 'a' + 10; };
      std::vector<char> result;
      for (std::size_t i = 0; i + 1 < text.size(); i += 2)
         result.push_back(static_cast<char>(nibble(text[i]) * 16 + nibble(text[i + 1])));
      return result;
   }
   Checksum256 checksum(const rapidjson::Value& v)
   {
      const auto  bytes = unhex(v);
      Checksum256 result;
      REQUIRE(bytes.size() == result.size());
      std::memcpy(result.data(), bytes.data(), result.size());
      return result;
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
#ifndef COMPILING_WASM
      // A place the tree does not have: no proof is made for it
      const auto count = static_cast<std::uint32_t>(c.leaves.size());
      CHECK_THROWS(makeInclusionProof(tree, count, c.subjective, c.proofHash, c.headerBytes));
      CHECK_THROWS(
          makeInclusionProof(tree, 0xffffffffu, c.subjective, c.proofHash, c.headerBytes));
#endif
      // The bytes of the header are the bytes the block's id is the hash
      // of: no code of auth services, and a header a reader can unpack
      CHECK(headerWithoutAuthCode(c.headerBytes) == c.headerBytes);
      CHECK(psio::from_pssz<BlockHeader>(c.expected.header).trxHash == c.header.trxHash);

      const auto shown = inclusionProofBlock(c.transactionId, c.expected);
      REQUIRE(shown.has_value());
      CHECK(*shown == c.blockId);
      CHECK(checkInclusionProof(c.transactionId, c.expected, c.blockId));
      // The record's packing is the one written out by hand, and the
      // check of the bytes says what the check of the record says
      const auto packed = psio::to_pssz(c.expected);
      CHECK(packed == packedByHand(c.expected));
      CHECK(psio::from_pssz<InclusionProof>(packed) == c.expected);
      CHECK(inclusionProofBlock(c.transactionId, std::span<const char>{packed}) == c.blockId);
      CHECK(checkInclusionProof(c.transactionId, std::span<const char>{packed}, c.blockId));
      // (the header's optional members are there, each where a case has it)
      {
         const auto read = psio::from_pssz<BlockHeader>(c.expected.header);
         CHECK(read.newConsensus == c.header.newConsensus);
         CHECK(read.previousDelta == c.header.previousDelta);
         CHECK(read.deltaSet == c.header.deltaSet);
         CHECK(read.deploymentRoot == hashOf("deployment root"));
         CHECK(!read.authCode);
         CHECK(read.previous == c.header.previous);
         CHECK(read.blockNum == c.header.blockNum);
      }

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
   std::size_t records = 0;
   for (const auto& r : refusedCases())
   {
      INFO(r.name);
      const std::span<const char> packed{r.packed};
      CHECK(!checkInclusionProof(r.transactionId, packed, r.blockId));
      // What is a record at all is refused as a record too; the rest are
      // bytes no record is packed to
      if (isExactPssz<InclusionProof>(packed))
      {
         ++records;
         CHECK(!checkInclusionProof(r.transactionId, psio::from_pssz<InclusionProof>(packed),
                                    r.blockId));
      }
   }
   // (the first ten, a byte after the record, and one byte short, which
   // is a record with a shorter header)
   CHECK(records == 12);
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
   // A header a reader that skips would take: one place more at the end
   // of its fixed part, a sixth that no node knows, which holds nothing
   // (the form sixthEmptyAfterDeploymentRoot of block-header-v2.json,
   // made here from a header of five places: the last of its own is that
   // of deploymentRoot).
   // Not the bytes a header is packed to, so not a header here (the rule
   // of psibase/exactPssz.hpp); refused before its hash is asked.
   {
      REQUIRE(c.header.previousDelta);
      REQUIRE(c.header.deploymentRoot);
      auto          changed = c.expected;
      auto&         h       = changed.header;
      std::uint32_t fixed;
      std::memcpy(&fixed, h.data(), 4);
      REQUIRE(fixed == 152 + 20);
      // (the length of the fixed part, and each of the five places)
      for (std::size_t at : {0u, 4u + 152u, 4u + 156u, 4u + 160u, 4u + 164u, 4u + 168u})
      {
         std::uint32_t v;
         std::memcpy(&v, h.data() + at, 4);
         v += 4;
         std::memcpy(h.data() + at, &v, 4);
      }
      // (where the header ends, counted as the places count: from the
      // first byte after the length; four bytes more and four not counted)
      const auto    end = static_cast<std::uint32_t>(h.size() + 4 - 4);
      const char*   e   = reinterpret_cast<const char*>(&end);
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

// EVERY REFUSED CASE OF THE FILE, read from the file: the check of the
// packed bytes says no. Nineteen are the ones built above (the last test
// holds the file to them). The twentieth is built by the file's maker
// alone, and is held here to what makes it a case:
//
// A PROOF'S HEADER IS HELD TO EXACTNESS INSIDE ITS CONSENSUS RECORD TOO
// (doc/consensus/header-v2.md, L3). It is the proof of the case with new
// producers, with one claim of the header's record in the longer form that
// a transaction's reader takes: a fixed part of 40 where a claim's is 36.
// The record is exactly a record. A plain reader READS the header in it,
// as the header of that case. The id the file gives is the id of the
// header's bytes as they are. It is refused because those bytes are not
// the packing of the header they hold. The twin of
// a_proof_whose_header_holds_a_claim_in_a_longer_form_is_refused in
// rust/psibase/tests/inclusion_proof.rs.
TEST_CASE("Every refused case of the vector file proves nothing, a header that is not exact too",
          "[inclusion-proof]")
{
   const auto  doc     = loadVectors();
   const auto& refused = doc["refused"];
   REQUIRE(refused.IsArray());
   REQUIRE(refused.Size() == 20);
   for (const auto& r : refused.GetArray())
   {
      INFO(r["name"].GetString());
      const auto packed = unhex(r["packed"]);
      CHECK(!checkInclusionProof(checksum(r["transactionId"]), std::span<const char>{packed},
                                 checksum(r["blockId"])));
   }

   const auto&            last = refused[refused.Size() - 1];
   const std::string_view name{last["name"].GetString(), last["name"].GetStringLength()};
   REQUIRE(name.find("one claim has a fixed part of 40") != std::string_view::npos);
   const auto of = makeCase(theLongerClaimIsOf, 3, 1, false, Header::producers);
   const auto transactionId = checksum(last["transactionId"]);
   const auto blockId       = checksum(last["blockId"]);
   const auto packed        = unhex(last["packed"]);
   CHECK(transactionId == of.transactionId);
   // Exactly a record, and that case's record but for its header
   REQUIRE(isExactPssz<InclusionProof>(std::span<const char>{packed}));
   const auto record = psio::from_pssz<InclusionProof>(std::span<const char>{packed});
   {
      auto withThePlainHeader   = record;
      withThePlainHeader.header = of.headerBytes;
      CHECK(withThePlainHeader == of.expected);
   }
   // The header in it is four bytes longer; a plain reader reads it as
   // that case's header, so it is not the packing of the header it holds
   const std::span<const char> header{record.header};
   REQUIRE(psio::validate_pssz<BlockHeader>(header).ok());
   const auto read = psio::from_pssz<BlockHeader>(header);
   CHECK(psio::to_pssz(read) == of.headerBytes);
   CHECK(record.header.size() == of.headerBytes.size() + 4);
   CHECK(!isExactPssz<BlockHeader>(header));
   // The id the file gives is the id of the header's bytes as they are
   // given, which is another than that case's
   auto ofTheBytes = sha256(record.header.data(), record.header.size());
   for (int i = 0; i < 4; ++i)
      ofTheBytes[i] = static_cast<unsigned char>(read.blockNum >> (24 - 8 * i));
   CHECK(ofTheBytes == blockId);
   CHECK(blockId != of.blockId);
   // And it shows no block at all: not the one given, not that case's
   CHECK(!inclusionProofBlock(transactionId, record));
   CHECK(!inclusionProofBlock(transactionId, std::span<const char>{packed}));
   for (const auto& block : {blockId, of.blockId})
   {
      CHECK(!checkInclusionProof(transactionId, record, block));
      CHECK(!checkInclusionProof(transactionId, std::span<const char>{packed}, block));
   }
   // (with its own header the record proves its block)
   CHECK(checkInclusionProof(of.transactionId, of.expected, of.blockId));
}

// THE FILE IS WHAT IS BUILT HERE, to the byte, but for what its maker
// alone writes: its line `about` and its last refused case (read in the
// test above). The native program reads the tree's file
// (doc/consensus/vectors/inclusion-proof.json). The wasm program reads the
// build's copy of it, psibase-common-tests-vectors/inclusion-proof.json in
// the build directory, which a configure of the build takes from the
// tree. Neither writes: the file is made again by its maker,
// rust/psibase/tests/inclusion_proof_vectors.rs.
TEST_CASE("The vector file of inclusion proofs is what this test builds", "[inclusion-proof]")
{
   std::ifstream in(PSIBASE_INCLUSION_PROOF_VECTORS, std::ios::binary);
   REQUIRE(in.good());
   const std::string file{std::istreambuf_iterator<char>(in), {}};
   const auto        built = builtText();

   // The first line and the line `about`, then what is built here
   const std::string_view opening = "{\n \"about\": \"";
   REQUIRE(file.starts_with(opening));
   const auto at = file.find(" \"proves\": [\n");
   REQUIRE(at != std::string::npos);
   CHECK(std::count(file.begin(), file.begin() + at, '\n') == 2);
   REQUIRE(file.size() > at + built.size());
   CHECK(file.substr(at, built.size()) == built);

   // After it: the one refused case more (four lines), and the two lines
   // that close the list and the file
   const std::string_view rest{file.data() + at + built.size(), file.size() - at - built.size()};
   const std::string      lastBegins =
       std::string("  {\"name\": \"of the case `") + theLongerClaimIsOf + "`: ";
   CHECK(rest.starts_with(lastBegins));
   CHECK(rest.ends_with("\"}\n ]\n}\n"));
   CHECK(std::count(rest.begin(), rest.end(), '\n') == 6);
}
