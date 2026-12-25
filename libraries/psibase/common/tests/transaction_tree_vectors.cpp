// doc/consensus/vectors/transaction-tree.json (gofractally/psibase#3278),
// read as its description says a reader does
// (doc/consensus/vectors/README.md, "transaction-tree.json"): every leaf
// from its inputs, every node from its two sides, its level, its index and
// the case's `previous`, the root, trxHash and every path; every path
// folded to the root; and what every entry of `folds` folds to.
//
// The file is written by the Rust tree's test
// (rust/psibase/tests/transaction_tree.rs). This is the C++ tree held to
// the same bytes.

#include <psibase/TransactionTree.hpp>

#include <catch2/catch_all.hpp>
#include <rapidjson/document.h>

#include <cstdint>
#include <cstring>
#include <fstream>
#include <iterator>
#include <map>
#include <optional>
#include <string>
#include <string_view>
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
      REQUIRE(v.IsString());
      std::string_view text{v.GetString(), v.GetStringLength()};
      REQUIRE(text.size() % 2 == 0);
      auto nibble = [](char ch) -> unsigned { return ch <= '9' ? ch - '0' : ch - 'a' + 10; };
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

   // A hash of the file: 32 bytes a leaf, 16 a node, none the root of a
   // tree without leaves. Any other length is no hash of the tree.
   std::optional<TreeHash> treeHash(const rapidjson::Value& v)
   {
      auto bytes = unhex(v);
      if (bytes.size() != 32 && bytes.size() != 16 && !bytes.empty())
         return std::nullopt;
      TreeHash result;
      result.size = static_cast<std::uint8_t>(bytes.size());
      std::memcpy(result.bytes.data(), bytes.data(), bytes.size());
      return result;
   }

   Checksum256 hashOfText(std::string_view text, std::optional<std::uint32_t> number = {})
   {
      std::vector<char> bytes{text.begin(), text.end()};
      if (number)
         for (int i = 0; i < 4; ++i)
            bytes.push_back(static_cast<char>(*number >> (8 * i)));
      return sha256(bytes.data(), bytes.size());
   }

   // The inputs of transaction i, by the file's rule
   Checksum256 ruleId(std::uint32_t i)
   {
      return hashOfText("psibase transaction tree vector transaction", i);
   }
   std::vector<std::vector<char>> ruleSubjective(std::uint32_t i)
   {
      if (i % 5 == 3)
         return {};
      std::vector<char>   number(8);
      const std::uint64_t value = 1000 + std::uint64_t{i};
      for (int b = 0; b < 8; ++b)
         number[b] = static_cast<char>(value >> (8 * b));
      return {number, {}};
   }

   std::vector<TreeHash> pathOf(const rapidjson::Value& v)
   {
      std::vector<TreeHash> result;
      for (const auto& entry : v.GetArray())
      {
         auto hash = treeHash(entry);
         REQUIRE(hash.has_value());
         result.push_back(*hash);
      }
      return result;
   }
}  // namespace

TEST_CASE("transaction tree: the vectors", "[transaction-tree][vectors]")
{
   auto        doc   = load(PSIBASE_TRANSACTION_TREE_VECTORS);
   const auto& cases = doc["cases"];
   REQUIRE(cases.IsArray());
   REQUIRE(cases.Size() == 49);
   const auto ruleProofHash = hashOfText("psibase transaction tree vector proofs");
   // (the root of each case, for `folds`)
   std::map<std::string, TreeHash> roots;
   std::size_t                     nodes = 0, paths = 0, leavesMade = 0;
   for (const auto& c : cases.GetArray())
   {
      const std::string name{c["name"].GetString()};
      INFO("case " << name);
      const auto          previous = checksum(c["previous"]);
      const std::uint32_t n        = c["numberOfTransactions"].GetUint();
      const auto          proofHash = checksum(c["proofHash"]);
      CHECK(proofHash == ruleProofHash);

      // Every leaf from its inputs: the file's, where it gives them, and
      // the rule's (the two are the same where both are there)
      std::vector<Checksum256> leaves;
      if (c.HasMember("transactions"))
      {
         const auto& trxs = c["transactions"];
         REQUIRE(trxs.Size() == n);
         for (std::uint32_t i = 0; i < n; ++i)
         {
            const auto&                    t  = trxs[i];
            const auto                     id = checksum(t["id"]);
            std::vector<std::vector<char>> subjective;
            for (const auto& item : t["subjectiveData"].GetArray())
               subjective.push_back(unhex(item));
            CHECK(id == ruleId(i));
            CHECK(subjective == ruleSubjective(i));
            const auto subjectiveHash = subjectiveDataHash(subjective);
            CHECK(subjectiveHash == checksum(t["subjectiveDataHash"]));
            leaves.push_back(transactionLeaf(id, subjectiveHash));
         }
      }
      else
      {
         for (std::uint32_t i = 0; i < n; ++i)
            leaves.push_back(transactionLeaf(ruleId(i), subjectiveDataHash(ruleSubjective(i))));
      }
      // null is "not there"; "" is a record of no bytes, which has its leaf
      if (!c["failedEvents"].IsNull())
         leaves.push_back(failedEventsLeaf(unhex(c["failedEvents"])));
      if (!c["deltaCommits"].IsNull())
         leaves.push_back(deltaCommitsLeaf(unhex(c["deltaCommits"])));
      REQUIRE(leaves.size() == c["numberOfLeaves"].GetUint());
      leavesMade += leaves.size();
      if (c.HasMember("leaves"))
      {
         REQUIRE(c["leaves"].Size() == leaves.size());
         for (std::size_t i = 0; i < leaves.size(); ++i)
            CHECK(leaves[i] == checksum(c["leaves"][static_cast<rapidjson::SizeType>(i)]));
      }

      // Every node from its two sides, its level and its index
      if (c.HasMember("nodes"))
      {
         for (const auto& node : c["nodes"].GetArray())
         {
            const auto left  = treeHash(node["left"]);
            const auto right = treeHash(node["right"]);
            const auto value = treeHash(node["value"]);
            REQUIRE((left && right && value));
            CHECK(value->size == 16);
            CHECK(treeNode(previous, node["level"].GetUint(), node["index"].GetUint(), *left,
                           *right) == *value);
            ++nodes;
         }
      }

      // The root, as the leaves are fed one at a time, and trxHash
      TransactionTree tree(previous);
      for (const auto& leaf : leaves)
         tree.push(leaf);
      const auto root     = tree.root();
      const auto expected = treeHash(c["executionRoot"]);
      REQUIRE(expected.has_value());
      CHECK(root == *expected);
      CHECK(root.size == (leaves.empty() ? 0 : leaves.size() == 1 ? 32 : 16));
      CHECK(trxHashOf(root, proofHash) == checksum(c["trxHash"]));
      roots[name] = *expected;
      // (the top node is the last of `nodes`)
      if (c.HasMember("nodes") && c["nodes"].Size() > 0)
         CHECK(*treeHash(c["nodes"][c["nodes"].Size() - 1]["value"]) == root);

      // Every path: made here, and folded to the root
      for (const auto& p : c["paths"].GetArray())
      {
         const std::uint32_t place = p["place"].GetUint();
         INFO("place " << place);
         REQUIRE(place < leaves.size());
         CHECK(leaves[place] == checksum(p["leaf"]));
         const auto path = pathOf(p["path"]);
         CHECK(transactionTreePath(previous, leaves, place) == std::optional{path});
         const auto folded = foldTransactionTreePath(
             previous, leaves[place], place, static_cast<std::uint32_t>(leaves.size()), path);
         REQUIRE(folded.has_value());
         CHECK(*folded == root);
         ++paths;
      }
      if (c.HasMember("leaves"))
         CHECK(c["paths"].Size() == leaves.size());
   }
   // (so that a file with nothing in it does not pass)
   CHECK(nodes > 100);
   CHECK(paths > 150);
   CHECK(leavesMade > 4 * 812);

   const auto& folds = doc["folds"];
   REQUIRE(folds.IsArray());
   REQUIRE(folds.Size() == 27);
   int isRoot = 0, another = 0, none = 0, noCase = 0;
   for (const auto& f : folds.GetArray())
   {
      INFO("fold: " << f["what"].GetString());
      const auto previous = checksum(f["previous"]);
      const auto leaf     = checksum(f["leaf"]);
      // An entry can have the wrong length on purpose: a hash of the tree
      // is 32 or 16 bytes, and it is folding that refuses the one that is
      // of the other length for its place
      const auto path   = pathOf(f["path"]);
      const auto folded = foldTransactionTreePath(previous, leaf, f["place"].GetUint(),
                                                  f["numberOfLeaves"].GetUint(), path);
      // An entry without a case (`of` null): a number of leaves no file
      // can hold a tree of. There is no root to compare with; what
      // folding gives is in `folded`.
      if (f["of"].IsNull())
      {
         CHECK(f["executionRoot"].IsNull());
         CHECK(!f["isTheRoot"].GetBool());
         CHECK(f["numberOfLeaves"].GetUint() > (std::uint32_t{1} << 31));
         if (f["folded"].IsNull())
            CHECK(!folded.has_value());
         else
         {
            REQUIRE(folded.has_value());
            CHECK(*folded == *treeHash(f["folded"]));
         }
         ++noCase;
         continue;
      }
      const auto root = roots.find(f["of"].GetString());
      REQUIRE(root != roots.end());
      CHECK(root->second == *treeHash(f["executionRoot"]));
      if (f["folded"].IsNull())
      {
         CHECK(!folded.has_value());
         CHECK(!f["isTheRoot"].GetBool());
         ++none;
      }
      else
      {
         REQUIRE(folded.has_value());
         CHECK(*folded == *treeHash(f["folded"]));
         CHECK((*folded == root->second) == f["isTheRoot"].GetBool());
         ++(f["isTheRoot"].GetBool() ? isRoot : another);
      }
   }
   // Each of the three outcomes is in the file
   CHECK(isRoot > 0);
   CHECK(another > 0);
   CHECK(none > 0);
   // and the four of trees of more than 2^31 leaves
   CHECK(noCase == 4);
}
